use macworp_core::entities::LogStream;
use thiserror::Error;

use crate::{
    container_runtime::BoxFuture,
    executors::{Job, Outcome},
    progress::ProgressUpdate,
};

#[derive(Debug, Error)]
#[error("{0}")]
pub struct Error(pub String);

/// Where a worker gets its jobs from and reports to. In-process on desktop, over HTTPS for
/// remote workers (P3), both behind this trait.
pub trait JobSource: Send + Sync {
    /// Takes the next queued run and marks it running, `None` if there is nothing to do.
    fn claim(&self) -> BoxFuture<'_, Result<Option<Job>, Error>>;

    /// Appends a chunk of lines of one stream to the run's log.
    fn append_logs(
        &self,
        run_id: i64,
        stream: LogStream,
        lines: Vec<String>,
    ) -> BoxFuture<'_, Result<(), Error>>;

    /// Stores the progress the engine reported (absolute numbers). An error report is also added
    /// to the run's log.
    fn report_progress(
        &self,
        run_id: i64,
        update: ProgressUpdate,
    ) -> BoxFuture<'_, Result<(), Error>>;

    /// Records the container runtime the worker chose for the run, shown in the run's details.
    /// Optional: sources that keep no such record leave the default, which does nothing.
    ///
    /// # Arguments
    /// * `run_id` - the run being started
    /// * `runtime` - runtime name (`podman`, `docker`, `wslc`)
    fn report_runtime(&self, run_id: i64, runtime: String) -> BoxFuture<'_, Result<(), Error>> {
        let _ = (run_id, runtime);
        Box::pin(async { Ok(()) })
    }

    /// A user asked to stop the run.
    fn cancel_requested(&self, run_id: i64) -> BoxFuture<'_, Result<bool, Error>>;

    /// Moves the run to its terminal status.
    fn finish(&self, run_id: i64, outcome: Outcome) -> BoxFuture<'_, Result<(), Error>>;
}
