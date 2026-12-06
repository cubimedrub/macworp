use std::sync::{Arc, OnceLock};

use macworp_backend::runtime_control::{BoxFuture, RuntimeControl, StartError};
use macworp_core::runtime_status::{
    EngineLimit, MemoryFix, RuntimeEntry, RuntimeState, RuntimeStatus, SleepStatus, StartOffer,
    StatusCheck, StatusLevel,
};
use macworp_core::workflow_configuration::engine::Engine;
use macworp_worker::container_runtime::{
    doctor, Candidate, CandidateState, Check, CheckStatus, DoctorReport, EngineStart,
    MemoryAdjustment, MemoryRange, RuntimeInfo, RuntimeKind, RuntimePreference, RuntimeSet,
};
use macworp_worker::sleep_prevention::SleepPrevention;
use tokio::sync::watch;

/// Initial status, handed to the UI through the launch context.
#[derive(Clone)]
pub struct InitialRuntimeStatus(pub RuntimeStatus);

/// Snapshot for the UI. With several usable runtimes the kind lists all of them
/// (`podman + docker`) and the first one's version is shown; rootless is only reported when
/// every runtime agrees on it, a single rootful runtime wins.
pub fn to_status(report: &DoctorReport) -> RuntimeStatus {
    let infos: Vec<&RuntimeInfo> = report.runtimes.iter().map(|usable| &usable.info).collect();
    let combined = infos.first().map(|first| RuntimeInfo {
        kind: first.kind,
        version: if infos.len() == 1 {
            first.version.clone()
        } else {
            String::new()
        },
        rootless: if infos.iter().any(|info| info.rootless == Some(false)) {
            Some(false)
        } else if infos.iter().all(|info| info.rootless == Some(true)) {
            Some(true)
        } else {
            None
        },
        storage_root: None,
        socket: None,
        socket_exists: None,
        unsupported_socket: None,
        memory_bytes: None,
    });
    let mut status = from_parts(
        combined.as_ref(),
        &report.checks,
        report.is_ok(),
        report.unavailable_engines(),
    );
    if infos.len() > 1 {
        status.kind = Some(
            infos
                .iter()
                .map(|info| format!("{} {}", info.kind, info.version))
                .collect::<Vec<_>>()
                .join(" + "),
        );
        status.version = None;
    }
    status
}

static PREFERENCE: OnceLock<RuntimePreference> = OnceLock::new();

/// Sets the container runtime the user enforced (`--container-runtime`), once at startup.
pub fn set_preference(preference: RuntimePreference) {
    PREFERENCE.set(preference).ok();
}

/// The enforced container runtime, `Auto` if none was set.
pub fn preference() -> RuntimePreference {
    PREFERENCE.get().copied().unwrap_or_default()
}

/// What the Settings page needs to let the user change the memory of the container VM of every
/// usable runtime that allows it (not Linux, not wslc, no machine found), in preference order.
///
/// # Arguments
/// * `report` - the doctor report the status is built from
pub async fn memory_fixes(report: &DoctorReport) -> Vec<MemoryFix> {
    let mut fixes = Vec::new();
    for usable in &report.runtimes {
        fixes.extend(memory_fix_of(&usable.info).await);
    }
    fixes
}

/// Why each usable runtime cannot run the engines no usable runtime can run, for the hints.
///
/// # Arguments
/// * `report` - the doctor report the status is built from
pub fn engine_limits(report: &DoctorReport) -> Vec<EngineLimit> {
    report
        .unavailable_engines()
        .into_iter()
        .flat_map(|engine| {
            report.runtimes.iter().filter_map(move |usable| {
                let kind = usable.info.kind;
                kind.unsupported_reason(&engine).map(|reason| EngineLimit {
                    engine: engine.clone(),
                    runtime: kind.to_string(),
                    reason: reason.to_string(),
                })
            })
        })
        .collect()
}

/// The memory offer for one runtime, `None` if its memory cannot be changed from here.
///
/// # Arguments
/// * `info` - what the runtime reported about itself
async fn memory_fix_of(info: &RuntimeInfo) -> Option<MemoryFix> {
    let adjustment = MemoryAdjustment::detect(info.kind).await?;
    let range = MemoryRange::of_this_host()?;
    Some(MemoryFix {
        runtime: info.kind.to_string(),
        current_mebibytes: info.memory_bytes.map(|bytes| bytes / 1024 / 1024),
        host_mebibytes: MemoryRange::host_mebibytes().unwrap_or(0),
        minimum_mebibytes: range.minimum_mebibytes,
        maximum_mebibytes: range.maximum_mebibytes,
        start_mebibytes: range.start_mebibytes,
        step_mebibytes: range.step_mebibytes,
        warning_mebibytes: range.warning_mebibytes,
        impact: adjustment.impact().to_string(),
    })
}

/// Every runtime the doctor looked for with its state in plain words. A runtime that does not
/// answer is `Stopped` (with an offer to start it) when the app knows how to start it.
///
/// # Arguments
/// * `candidates` - what the doctor found out about each runtime
/// * `starts` - what the app can start on this computer, see [`EngineStart::detect_all`]
pub fn runtime_entries(
    candidates: &[Candidate],
    starts: &[(RuntimeKind, EngineStart)],
) -> Vec<RuntimeEntry> {
    candidates
        .iter()
        .map(|candidate| {
            let name = candidate.kind.to_string();
            let start = starts
                .iter()
                .find(|(kind, _)| *kind == candidate.kind)
                .map(|(_, start)| start);
            let (state, detail, start_offer) = match (&candidate.state, start) {
                (CandidateState::Usable { version }, _) => {
                    (RuntimeState::Usable, version.clone(), None)
                }
                (CandidateState::Unreachable { reason }, Some(start)) => (
                    RuntimeState::Stopped,
                    format!("{} is not running ({reason})", start.name()),
                    Some(StartOffer {
                        name: start.name(),
                        impact: start.impact().to_string(),
                    }),
                ),
                (CandidateState::Unreachable { reason }, None) => {
                    (RuntimeState::Unreachable, reason.clone(), None)
                }
                (CandidateState::NotInstalled { binary, searched }, _) => (
                    RuntimeState::NotInstalled,
                    match searched {
                        Some(path) => format!("`{binary}` not found on PATH ({path})"),
                        None => format!("`{binary}` not found, PATH is not set"),
                    },
                    None,
                ),
            };
            RuntimeEntry {
                name,
                state,
                detail,
                start_offer,
            }
        })
        .collect()
}

/// The status of a doctor report with the things the UI can offer (more memory, starting).
///
/// # Arguments
/// * `report` - what the doctor found
pub async fn status_of(report: &DoctorReport) -> RuntimeStatus {
    let mut status = to_status(report);
    status.memory_fixes = memory_fixes(report).await;
    status.engine_limits = engine_limits(report);
    let starts = if report
        .candidates
        .iter()
        .any(|candidate| !matches!(candidate.state, CandidateState::Usable { .. }))
    {
        EngineStart::detect_all(&preference().kinds()).await
    } else {
        Vec::new()
    };
    status.runtimes = runtime_entries(&report.candidates, &starts);
    status
}

/// What MAcWorP keeps on disk and the container VM must see: name for messages and path. Asked
/// again at every check, the user can move the folders in the settings.
pub type Folders = Arc<dyn Fn() -> Vec<(String, std::path::PathBuf)> + Send + Sync>;

/// The container runtime of this computer, served by the backend under `/runtime`. Keeps the
/// status of the last check; the UI never runs the doctor itself.
pub struct DesktopRuntime {
    /// Status of the last check
    status: std::sync::Mutex<RuntimeStatus>,
    /// The usable runtimes, `None` while none answers. The embedded worker waits on it: when a
    /// runtime appears (the user started the engine) it starts working.
    runtimes: watch::Sender<Option<RuntimeSet>>,
    /// The folders the VM must see
    folders: Folders,
    /// Keeps the computer awake while runs execute; shared with the embedded worker
    sleep: Arc<SleepPrevention>,
}

impl DesktopRuntime {
    /// Starts with the status of the check made at startup.
    ///
    /// # Arguments
    /// * `status` - the status to serve until the next check
    /// * `runtimes` - publishes the usable runtimes to the embedded worker
    /// * `folders` - the folders the VM must see, checked with every check
    pub fn new(
        status: RuntimeStatus,
        runtimes: watch::Sender<Option<RuntimeSet>>,
        folders: Folders,
    ) -> Self {
        Self {
            status: std::sync::Mutex::new(status),
            runtimes,
            folders,
            sleep: SleepPrevention::system(),
        }
    }

    /// The sleep prevention the embedded worker holds while a run executes.
    pub fn sleep_prevention(&self) -> Arc<SleepPrevention> {
        Arc::clone(&self.sleep)
    }

    /// Checks the runtime, keeps the result as the latest status and hands newly usable
    /// runtimes to the embedded worker.
    async fn checked(&self) -> RuntimeStatus {
        let (status, runtimes) = check(&self.folders).await;
        if runtimes.is_some() {
            // The embedded worker is replaced when the set of usable runtimes changes
            self.runtimes.send_if_modified(|current| {
                if current.as_ref().map(RuntimeSet::kinds)
                    == runtimes.as_ref().map(RuntimeSet::kinds)
                {
                    false
                } else {
                    *current = runtimes;
                    true
                }
            });
        }
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status.clone();
        status
    }

    /// Starts one stopped engine, also while another runtime works, then checks again.
    ///
    /// # Arguments
    /// * `runtime` - program name of the runtime to start, as listed in the status
    async fn start_engine(&self, runtime: String) -> Result<RuntimeStatus, StartError> {
        let stopped = self
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .runtimes
            .iter()
            .any(|entry| entry.name == runtime && entry.state == RuntimeState::Stopped);
        let not_stopped = || StartError::NotStopped(format!("{runtime} is not stopped"));
        if !stopped {
            return Err(not_stopped());
        }
        let start = EngineStart::detect_all(&preference().kinds())
            .await
            .into_iter()
            .find(|(kind, _)| kind.to_string() == runtime)
            .map(|(_, start)| start)
            .ok_or_else(not_stopped)?;
        start
            .start()
            .await
            .map_err(|error| StartError::Failed(error.to_string()))?;
        Ok(self.checked().await)
    }

    /// Raises the memory of the container VM and restarts it, then checks again.
    ///
    /// # Arguments
    /// * `runtime` - program name of the runtime to change, as listed in `memory_fixes`
    /// * `mebibytes` - the memory the user chose
    async fn change_memory(
        &self,
        runtime: String,
        mebibytes: u64,
    ) -> Result<RuntimeStatus, String> {
        let report = doctor(preference()).await;
        let kind = report
            .runtimes
            .iter()
            .map(|usable| usable.info.kind)
            .find(|kind| kind.to_string() == runtime)
            .ok_or_else(|| format!("{runtime} is not available"))?;
        let adjustment = MemoryAdjustment::detect(kind)
            .await
            .ok_or("The memory of this container engine cannot be changed from here")?;
        adjustment
            .apply(mebibytes)
            .await
            .map_err(|error| error.to_string())?;
        Ok(self.checked().await)
    }
}

impl RuntimeControl for DesktopRuntime {
    fn status(&self) -> BoxFuture<'_, RuntimeStatus> {
        Box::pin(async {
            self.status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        })
    }

    fn refresh(&self) -> BoxFuture<'_, RuntimeStatus> {
        Box::pin(self.checked())
    }

    fn unavailable_engines(&self) -> Vec<Engine> {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unavailable_engines
            .clone()
    }

    fn engine_runtimes(
        &self,
    ) -> Option<Vec<macworp_core::workflow_configuration::container_runtimes::EngineRuntimes>> {
        use macworp_core::workflow_configuration::container_runtimes::EngineRuntimes;
        let current = self.runtimes.borrow();
        let set = current.as_ref()?;
        Some(
            Engine::all()
                .into_iter()
                .map(|engine| EngineRuntimes {
                    runtimes: set
                        .runtimes
                        .iter()
                        .filter(|runtime| runtime.supports_engine(&engine))
                        .map(|runtime| runtime.kind().into())
                        .collect(),
                    engine,
                })
                .collect(),
        )
    }

    fn runtime_problems(&self) -> Vec<macworp_core::runtime_status::RuntimeProblem> {
        use macworp_core::{
            runtime_status::RuntimeProblem,
            workflow_configuration::container_runtimes::ContainerRuntimeName,
        };
        let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        status
            .runtimes
            .iter()
            .filter(|entry| {
                matches!(
                    entry.state,
                    RuntimeState::Stopped | RuntimeState::Unreachable
                )
            })
            .filter_map(|entry| ContainerRuntimeName::from_name(&entry.name))
            .map(|runtime| RuntimeProblem {
                runtime,
                workers: 1,
            })
            .collect()
    }

    fn start(&self, runtime: String) -> BoxFuture<'_, Result<RuntimeStatus, StartError>> {
        Box::pin(self.start_engine(runtime))
    }

    fn adjust_memory(
        &self,
        runtime: String,
        mebibytes: u64,
    ) -> BoxFuture<'_, Result<RuntimeStatus, String>> {
        Box::pin(self.change_memory(runtime, mebibytes))
    }

    fn sleep_status(&self) -> SleepStatus {
        self.sleep.status()
    }
}

/// Runs the doctor check again, with the same runtime preference as at startup.
///
/// # Arguments
/// * `folders` - the folders the VM must see
///
/// # Returns
/// The status for the UI and the usable runtimes with their selection, `None` if there is none.
pub async fn check(folders: &Folders) -> (RuntimeStatus, Option<RuntimeSet>) {
    let mut report = doctor(preference()).await;
    report.check_shared_folders(&folders()).await;
    if report.is_ok() {
        tracing::info!("Container runtime:\n{report}");
    } else {
        tracing::warn!("No usable container runtime, workflows cannot run:\n{report}");
    }
    let status = status_of(&report).await;
    (status, report.into_runtime_set(preference()).ok())
}

/// [`check`] for callers that only need the status.
#[cfg(test)]
pub async fn check_runtime() -> RuntimeStatus {
    check(&(Arc::new(Vec::new) as Folders)).await.0
}

fn from_parts(
    info: Option<&RuntimeInfo>,
    checks: &[Check],
    ok: bool,
    unavailable_engines: Vec<Engine>,
) -> RuntimeStatus {
    RuntimeStatus {
        kind: info.map(|i| i.kind.to_string()),
        version: info.map(|i| i.version.clone()),
        rootless: info.and_then(|i| i.rootless),
        ok,
        checks: checks
            .iter()
            .map(|c| StatusCheck {
                name: c.name.clone(),
                level: match c.status {
                    CheckStatus::Ok => StatusLevel::Ok,
                    CheckStatus::Warn => StatusLevel::Warn,
                    CheckStatus::Fail => StatusLevel::Fail,
                },
                message: c.message.clone(),
            })
            .collect(),
        unavailable_engines,
        memory_fixes: vec![],
        runtimes: Vec::new(),
        engine_limits: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use macworp_worker::container_runtime::RuntimeKind;

    use super::*;

    fn info(rootless: Option<bool>) -> RuntimeInfo {
        RuntimeInfo {
            kind: RuntimeKind::Podman,
            version: "5.1.0".to_string(),
            rootless,
            storage_root: None,
            socket: None,
            socket_exists: None,
            unsupported_socket: None,
            memory_bytes: None,
        }
    }

    fn check(status: CheckStatus) -> Check {
        Check {
            name: "rootless".to_string(),
            status,
            message: "msg".to_string(),
        }
    }

    #[test]
    fn rootless_runtime() {
        let status = from_parts(
            Some(&info(Some(true))),
            &[check(CheckStatus::Ok)],
            true,
            vec![],
        );
        assert_eq!(status.kind.as_deref(), Some("podman"));
        assert_eq!(status.version.as_deref(), Some("5.1.0"));
        assert_eq!(status.rootless, Some(true));
        assert_eq!(status.level(), StatusLevel::Ok);
    }

    #[test]
    fn rootful_runtime_warns() {
        let status = from_parts(
            Some(&info(Some(false))),
            &[check(CheckStatus::Warn)],
            true,
            vec![],
        );
        assert_eq!(status.level(), StatusLevel::Warn);
        assert_eq!(status.checks[0].level, StatusLevel::Warn);
    }

    #[test]
    fn no_runtime() {
        let status = from_parts(
            None,
            &[check(CheckStatus::Fail)],
            false,
            vec![
                Engine::Nextflow,
                Engine::Snakemake,
                Engine::Cwl,
                Engine::Container,
            ],
        );
        assert_eq!(status.unavailable_engines.len(), 4);
        assert_eq!(status.kind, None);
        assert_eq!(status.level(), StatusLevel::Fail);
        assert_eq!(status.checks[0].message, "msg");
    }

    #[test]
    fn runtime_with_failed_check() {
        let status = from_parts(
            Some(&info(Some(true))),
            &[check(CheckStatus::Fail)],
            false,
            vec![],
        );
        assert_eq!(status.kind.as_deref(), Some("podman"));
        assert_eq!(status.level(), StatusLevel::Fail);
    }

    /// Runs the whole adjustment the Settings button asks the backend for, against the real
    /// runtime: restarts the container engine, so it only runs on request
    /// (`MACWORP_ADJUST_MEBIBYTES=4608`). The active-run check is the backend's, not tested here.
    #[tokio::test]
    #[ignore = "restarts the container engine"]
    async fn settings_button_adjusts_the_real_runtime() {
        let mebibytes: u64 = std::env::var("MACWORP_ADJUST_MEBIBYTES")
            .expect("set MACWORP_ADJUST_MEBIBYTES")
            .parse()
            .unwrap();
        let folders: Folders = Arc::new(Vec::new);
        let (status, runtimes) = super::check(&folders).await;
        let name = status
            .memory_fixes
            .first()
            .expect("no runtime with adjustable memory")
            .runtime
            .clone();
        let runtime = DesktopRuntime::new(status, watch::channel(runtimes).0, folders);
        let status = runtime.adjust_memory(name, mebibytes).await.unwrap();
        println!("{:?}", status.memory_fixes);
    }

    /// Starts the real stopped engine the way the "Start" button does and prints the new
    /// status. Starts a podman machine or Docker Desktop, so it only runs on request.
    #[tokio::test]
    #[ignore = "starts the container engine"]
    async fn start_button_starts_the_real_engine() {
        let folders: Folders = Arc::new(Vec::new);
        let (status, runtimes) = super::check(&folders).await;
        println!("before: ok={} runtimes={:?}", status.ok, status.runtimes);
        let stopped = status
            .runtimes
            .iter()
            .find(|entry| entry.state == RuntimeState::Stopped)
            .expect("no stopped runtime to start")
            .name
            .clone();
        let (sender, mut receiver) = watch::channel(runtimes);
        let runtime = DesktopRuntime::new(status, sender, folders);
        let after = runtime.start(stopped).await.unwrap();
        println!("after: ok={} runtimes={:?}", after.ok, after.runtimes);
        assert!(after.ok);
        // The embedded worker would be told now
        assert!(receiver.borrow_and_update().is_some());
    }

    fn candidate(kind: RuntimeKind, state: CandidateState) -> Candidate {
        Candidate { kind, state }
    }

    /// A stopped Podman machine is listed with its reason and an offer next to a working Docker;
    /// a runtime that is not installed gets no offer, only where it was searched.
    #[test]
    fn entries_list_every_runtime_with_state_and_offer() {
        let candidates = [
            candidate(
                RuntimeKind::Podman,
                CandidateState::Unreachable {
                    reason: "connection refused".into(),
                },
            ),
            candidate(
                RuntimeKind::Docker,
                CandidateState::Usable {
                    version: "29.9.3".into(),
                },
            ),
            candidate(
                RuntimeKind::Wslc,
                CandidateState::NotInstalled {
                    binary: "wslc".into(),
                    searched: Some("/usr/bin".into()),
                },
            ),
        ];
        let starts = [(
            RuntimeKind::Podman,
            EngineStart::PodmanMachine {
                name: "default".into(),
            },
        )];
        let entries = runtime_entries(&candidates, &starts);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "podman");
        assert_eq!(entries[0].state, RuntimeState::Stopped);
        assert!(entries[0].detail.contains("connection refused"));
        assert_eq!(
            entries[0].start_offer.as_ref().map(|o| o.name.as_str()),
            Some("podman machine default")
        );
        assert_eq!(entries[1].state, RuntimeState::Usable);
        assert_eq!(entries[1].detail, "29.9.3");
        assert!(entries[1].start_offer.is_none());
        assert_eq!(entries[2].state, RuntimeState::NotInstalled);
        assert!(entries[2].detail.contains("/usr/bin"));
        assert!(entries[2].start_offer.is_none());
    }

    /// A runtime that does not answer and cannot be started from the app is only unreachable,
    /// and a working runtime never gets an offer even when a start is planned for it.
    #[test]
    fn entries_without_a_start_are_unreachable_and_usable_ones_get_no_offer() {
        let candidates = [
            candidate(
                RuntimeKind::Docker,
                CandidateState::Unreachable {
                    reason: "daemon down".into(),
                },
            ),
            candidate(
                RuntimeKind::Podman,
                CandidateState::Usable {
                    version: "6.1.4".into(),
                },
            ),
        ];
        let starts = [(
            RuntimeKind::Podman,
            EngineStart::PodmanMachine { name: "m".into() },
        )];
        let entries = runtime_entries(&candidates, &starts);
        assert_eq!(entries[0].state, RuntimeState::Unreachable);
        assert!(entries[0].start_offer.is_none());
        assert_eq!(entries[1].state, RuntimeState::Usable);
        assert!(entries[1].start_offer.is_none());
    }
}
