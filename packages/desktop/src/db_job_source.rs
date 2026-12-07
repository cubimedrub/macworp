use std::path::PathBuf;

use macworp_backend::models::{ProjectTable, Run, RunError, RunLogTable, RunTable};
use macworp_backend::reference_directory::ReferenceDirectory;
use macworp_core::entities::{FailureReason, LogStream, RunStatus};
use macworp_worker::{
    container_runtime::BoxFuture,
    executors::{Job, Outcome},
    job_source::{Error as SourceError, JobSource},
    progress::ProgressUpdate,
};
use sea_orm::{DatabaseConnection, EntityTrait};

/// [`JobSource`] of the embedded worker: claims queued runs straight from the backend database
/// and writes logs and results back.
pub struct DbJobSource {
    db: DatabaseConnection,
    /// Log bytes stored per run, `0` = unlimited
    max_log_bytes: u64,
    /// Location of the global reference data
    reference_directory: ReferenceDirectory,
    /// Location of the shared image cache
    apptainer_cache: ReferenceDirectory,
    /// Folder of the shared CWL step cache
    cwl_cache: PathBuf,
    /// The backend's storage root. A path stored relative to it (a local workflow folder below
    /// it) is resolved against it at every claim, like a remote worker does with its mount.
    /// `None` leaves paths as they are.
    storage_directory: Option<PathBuf>,
    /// What the embedded worker can run; a run it cannot serve (its workflow needs another
    /// runtime) stays queued. `None` claims every run.
    capabilities:
        Option<Vec<macworp_core::workflow_configuration::container_runtimes::EngineRuntimes>>,
}

fn source_error(error: impl std::fmt::Display) -> SourceError {
    SourceError(error.to_string())
}

impl DbJobSource {
    /// Source claiming runs from `db`.
    ///
    /// # Arguments
    /// * `db` - Backend database
    /// * `max_log_bytes` - Log size limit per run
    /// * `reference_directory` - Where the global reference data currently lives, read at every
    ///   claim so a change in the settings applies to the next run
    /// * `apptainer_cache` - Where the shared container image cache currently lives, read at
    ///   every claim like `reference_directory`
    /// * `cwl_cache` - Folder of the shared CWL step cache
    pub fn new(
        db: DatabaseConnection,
        max_log_bytes: u64,
        reference_directory: ReferenceDirectory,
        apptainer_cache: ReferenceDirectory,
        cwl_cache: PathBuf,
    ) -> Self {
        Self {
            db,
            max_log_bytes,
            reference_directory,
            apptainer_cache,
            cwl_cache,
            storage_directory: None,
            capabilities: None,
        }
    }

    /// Claims only the runs the worker can serve.
    ///
    /// # Arguments
    /// * `capabilities` - engines with the runtimes the worker starts them on, see
    ///   `macworp_worker::executors::capabilities`
    pub fn with_capabilities(
        mut self,
        capabilities: Vec<macworp_core::workflow_configuration::container_runtimes::EngineRuntimes>,
    ) -> Self {
        self.capabilities = Some(capabilities);
        self
    }

    /// Sets the storage root that relative paths of claimed jobs are resolved against.
    ///
    /// # Arguments
    /// * `storage_directory` - the backend's storage root, absolute
    pub fn with_storage_directory(mut self, storage_directory: PathBuf) -> Self {
        self.storage_directory = Some(storage_directory);
        self
    }

    /// Directory of the project a run belongs to, `None` if the project is gone or has no path
    async fn project_dir(&self, run: &Run) -> Result<Option<PathBuf>, SourceError> {
        let project = ProjectTable::find_by_id(run.project_id)
            .one(&self.db)
            .await
            .map_err(source_error)?;
        Ok(project.and_then(|project| project.path).map(PathBuf::from))
    }

    async fn finish_run(&self, run_id: i64, outcome: Outcome) -> Result<(), SourceError> {
        let (status, exit_code, error, reason) = match outcome {
            Outcome::Succeeded => (RunStatus::Succeeded, Some(0), None, None),
            Outcome::Failed {
                exit_code,
                error,
                reason,
            } => (RunStatus::Failed, exit_code, error, reason),
            Outcome::Cancelled => (RunStatus::Cancelled, None, None, None),
        };
        match RunTable::finish(&self.db, run_id, status, exit_code, error, reason).await {
            Ok(()) => Ok(()),
            // the result of a run that was already closed (e.g. deleted or cancelled) is not worth failing for
            Err(RunError::AlreadyFinished | RunError::NotFound) => {
                tracing::warn!("Run {run_id} was already closed, dropping its result");
                Ok(())
            }
            Err(e) => Err(source_error(e)),
        }
    }
}

impl JobSource for DbJobSource {
    fn claim(&self) -> BoxFuture<'_, Result<Option<Job>, SourceError>> {
        Box::pin(async move {
            loop {
                let claimed = match &self.capabilities {
                    Some(capabilities) => RunTable::claim_next_for(&self.db, capabilities).await,
                    None => RunTable::claim_next(&self.db).await,
                };
                let Some(run) = claimed.map_err(source_error)? else {
                    return Ok(None);
                };
                match self.project_dir(&run).await? {
                    Some(project_dir) => {
                        let mut job = Job {
                            run_id: run.id,
                            project_dir,
                            reference_dir: std::path::absolute(self.reference_directory.get()).ok(),
                            apptainer_cache: std::path::absolute(self.apptainer_cache.get()).ok(),
                            cwl_cache: std::path::absolute(&self.cwl_cache).ok(),
                            configuration: run.configuration,
                            progress: None,
                        };
                        if let Some(storage_directory) = &self.storage_directory {
                            job.resolve_storage(storage_directory);
                        }
                        return Ok(Some(job));
                    }
                    None => {
                        self.finish_run(
                            run.id,
                            Outcome::Failed {
                                exit_code: None,
                                error: Some("The project has no directory or was deleted".into()),
                                reason: Some(FailureReason::StartFailed),
                            },
                        )
                        .await?;
                    }
                }
            }
        })
    }

    fn append_logs(
        &self,
        run_id: i64,
        stream: LogStream,
        lines: Vec<String>,
    ) -> BoxFuture<'_, Result<(), SourceError>> {
        Box::pin(async move {
            RunLogTable::append(&self.db, run_id, stream, &lines, self.max_log_bytes)
                .await
                .map_err(source_error)
        })
    }

    fn report_progress(
        &self,
        run_id: i64,
        update: ProgressUpdate,
    ) -> BoxFuture<'_, Result<(), SourceError>> {
        Box::pin(async move {
            RunTable::set_progress(&self.db, run_id, update.total, update.done, update.message)
                .await
                .map_err(source_error)?;
            if let Some(error) = update.error {
                self.append_logs(run_id, LogStream::Engine, vec![error])
                    .await?;
            }
            Ok(())
        })
    }

    fn report_runtime(
        &self,
        run_id: i64,
        runtime: String,
    ) -> BoxFuture<'_, Result<(), SourceError>> {
        Box::pin(async move {
            RunTable::set_container_runtime(&self.db, run_id, &runtime)
                .await
                .map_err(source_error)
        })
    }

    fn cancel_requested(&self, run_id: i64) -> BoxFuture<'_, Result<bool, SourceError>> {
        Box::pin(async move {
            RunTable::is_cancel_requested(&self.db, run_id)
                .await
                .map_err(source_error)
        })
    }

    fn finish(&self, run_id: i64, outcome: Outcome) -> BoxFuture<'_, Result<(), SourceError>> {
        Box::pin(async move {
            // A failed write would leave the run `Running` forever, so try once more.
            match self.finish_run(run_id, outcome.clone()).await {
                Ok(()) => Ok(()),
                Err(first) => {
                    tracing::error!("Storing the result of run {run_id} failed, retrying: {first}");
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    self.finish_run(run_id, outcome).await
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use macworp_backend::models::{ActiveProject, ActiveRun, ActiveUser, RunLogColumn};
    use macworp_core::workflow_configuration::WorkflowConfiguration;
    use macworp_database_migration::{Migrator, MigratorTrait};
    use macworp_worker::{
        executors::{Executor, LogLine},
        worker::{Worker, WorkerOptions},
    };
    use sea_orm::{ActiveModelTrait, ColumnTrait, Database, QueryFilter, QueryOrder, Set};
    use tokio::sync::{mpsc, watch};

    use super::*;

    async fn setup() -> (DatabaseConnection, i64, i64, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::connect(format!(
            "sqlite://{}?mode=rwc",
            dir.path().join("db.sqlite").display()
        ))
        .await
        .unwrap();
        Migrator::up(&db, None).await.unwrap();
        let user = ActiveUser {
            username: Set("u".into()),
            firstname: Set("f".into()),
            lastname: Set("l".into()),
            email: Set("u@example.org".into()),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let project = ActiveProject {
            owner_id: Set(Some(user.id)),
            name: Set("p".into()),
            path: Set(Some(dir.path().display().to_string())),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        (db, user.id, project.id, dir)
    }

    async fn queue(db: &DatabaseConnection, user: i64, project: i64) -> i64 {
        queue_with(db, user, project, WorkflowConfiguration::default()).await
    }

    /// Queues a run with the given configuration and returns its id.
    ///
    /// # Arguments
    /// * `db` - database holding the project
    /// * `user` - id of the user starting the run
    /// * `project` - id of the project the run belongs to
    /// * `configuration` - workflow configuration snapshot of the run
    async fn queue_with(
        db: &DatabaseConnection,
        user: i64,
        project: i64,
        configuration: WorkflowConfiguration,
    ) -> i64 {
        ActiveRun {
            project_id: Set(project),
            started_by: Set(Some(user)),
            configuration: Set(configuration),
            parameters: Set(serde_json::Value::Object(Default::default())),
            comment: Set(String::new()),
            status: Set(RunStatus::Queued),
            cancel_requested: Set(false),
            locked: Set(false),
            created_at: Set(chrono::Utc::now()),
            ..Default::default()
        }
        .insert(db)
        .await
        .unwrap()
        .id
    }

    /// A local workflow folder below the storage root is stored relative to it; the claimed job
    /// has it resolved against the root, and a folder outside the root stays as it is.
    #[tokio::test]
    async fn claim_resolves_local_workflow_against_the_storage_root() {
        use macworp_core::workflow_configuration::source::Source;

        let (db, user, project, dir) = setup().await;
        let storage = dir.path().join("storage");
        let source = DbJobSource::new(
            db.clone(),
            0,
            ReferenceDirectory::new(PathBuf::from("reference")),
            ReferenceDirectory::new(PathBuf::from("images")),
            PathBuf::from("cwl"),
        )
        .with_storage_directory(storage.clone());

        let outside = dir.path().join("picked");
        for (stored, expected) in [
            (
                PathBuf::from("workflows/local/3"),
                storage.join("workflows/local/3"),
            ),
            (outside.clone(), outside),
        ] {
            let mut configuration = WorkflowConfiguration::default();
            let Source::Local(local) = configuration.source_mut() else {
                panic!("the default source is local");
            };
            *local.location_mut() = stored;
            queue_with(&db, user, project, configuration).await;

            let mut job = source.claim().await.unwrap().unwrap();
            let Source::Local(local) = job.configuration.source_mut() else {
                panic!("the source stays local");
            };
            assert_eq!(local.location(), &expected);
        }
    }

    #[tokio::test]
    async fn claim_log_finish_roundtrip() {
        let (db, user, project, dir) = setup().await;
        let source = DbJobSource::new(
            db.clone(),
            0,
            ReferenceDirectory::new(PathBuf::from("reference")),
            ReferenceDirectory::new(PathBuf::from("images")),
            PathBuf::from("cwl"),
        );
        assert!(source.claim().await.unwrap().is_none());

        let id = queue(&db, user, project).await;
        let job = source.claim().await.unwrap().unwrap();
        assert_eq!(job.run_id, id);
        assert_eq!(job.project_dir, dir.path());
        assert!(!source.cancel_requested(id).await.unwrap());

        source
            .append_logs(id, LogStream::Stdout, vec!["a".into(), "b".into()])
            .await
            .unwrap();
        source.finish(id, Outcome::Succeeded).await.unwrap();

        let run = RunTable::find_by_id(id).one(&db).await.unwrap().unwrap();
        assert_eq!(run.status, RunStatus::Succeeded);
        assert_eq!(run.exit_code, Some(0));
        let logs = RunLogTable::find()
            .filter(RunLogColumn::RunId.eq(id))
            .all(&db)
            .await
            .unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].content, "a\nb");
    }

    #[tokio::test]
    async fn run_without_project_path_fails_and_next_is_claimed() {
        let (db, user, project, _dir) = setup().await;
        let orphan_project = ActiveProject {
            owner_id: Set(Some(user)),
            name: Set("no path".into()),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let bad = queue(&db, user, orphan_project.id).await;
        let good = queue(&db, user, project).await;

        let source = DbJobSource::new(
            db.clone(),
            0,
            ReferenceDirectory::new(PathBuf::from("reference")),
            ReferenceDirectory::new(PathBuf::from("images")),
            PathBuf::from("cwl"),
        );
        let job = source.claim().await.unwrap().unwrap();
        assert_eq!(job.run_id, good);
        let bad = RunTable::find_by_id(bad).one(&db).await.unwrap().unwrap();
        assert_eq!(bad.status, RunStatus::Failed);
        assert!(bad.error.is_some());
    }

    #[tokio::test]
    async fn finishing_cancelled_run_is_not_an_error() {
        let (db, user, project, _dir) = setup().await;
        let id = queue(&db, user, project).await;
        let run = RunTable::find_by_id(id).one(&db).await.unwrap().unwrap();
        run.request_cancel(&db).await.unwrap();
        let source = DbJobSource::new(
            db.clone(),
            0,
            ReferenceDirectory::new(PathBuf::from("reference")),
            ReferenceDirectory::new(PathBuf::from("images")),
            PathBuf::from("cwl"),
        );
        source.finish(id, Outcome::Succeeded).await.unwrap();
        let run = RunTable::find_by_id(id).one(&db).await.unwrap().unwrap();
        assert_eq!(run.status, RunStatus::Cancelled);
    }

    /// Emits two lines, then reports success
    struct EchoExecutor;

    impl Executor for EchoExecutor {
        fn engine(&self) -> macworp_core::workflow_configuration::engine::Engine {
            WorkflowConfiguration::default().engine().clone()
        }

        fn run<'a>(
            &'a self,
            _job: &'a Job,
            logs: mpsc::Sender<LogLine>,
            _cancel: watch::Receiver<bool>,
        ) -> BoxFuture<'a, Outcome> {
            Box::pin(async move {
                for line in ["one", "two"] {
                    logs.send(LogLine {
                        stream: LogStream::Stdout,
                        line: line.into(),
                    })
                    .await
                    .unwrap();
                }
                Outcome::Succeeded
            })
        }
    }

    #[tokio::test]
    async fn worker_runs_queued_run_to_completion() {
        let (db, user, project, _dir) = setup().await;
        let id = queue(&db, user, project).await;
        let worker = Worker::new(
            Arc::new(DbJobSource::new(
                db.clone(),
                0,
                ReferenceDirectory::new(PathBuf::from("reference")),
                ReferenceDirectory::new(PathBuf::from("images")),
                PathBuf::from("cwl"),
            )),
            vec![Arc::new(EchoExecutor) as Arc<dyn Executor>],
            WorkerOptions {
                idle_interval: Duration::from_millis(20),
                ..Default::default()
            },
        );
        assert!(worker.run_next().await.unwrap());
        assert!(!worker.run_next().await.unwrap());

        let run = RunTable::find_by_id(id).one(&db).await.unwrap().unwrap();
        assert_eq!(run.status, RunStatus::Succeeded);
        let logs = RunLogTable::find()
            .filter(RunLogColumn::RunId.eq(id))
            .order_by_asc(RunLogColumn::Seq)
            .all(&db)
            .await
            .unwrap();
        // The worker may add warnings about the host (for example SELinux labels of the temporary
        // folder); only the output of the engine is compared.
        let text: Vec<&str> = logs
            .iter()
            .flat_map(|l| l.content.split('\n'))
            .filter(|line| !line.starts_with("Warning:"))
            .collect();
        assert_eq!(text, ["one", "two"]);
    }
}
