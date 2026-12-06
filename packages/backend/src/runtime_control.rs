//! What the desktop app lets its backend do with the container runtime of the machine it runs
//! on. The backend does not know how: the embedding app implements [`RuntimeControl`] with its
//! doctor and VM tooling, the `/runtime` routes only forward to it.

use std::{future::Future, pin::Pin};

use macworp_core::{
    runtime_status::{RuntimeProblem, RuntimeStatus, SleepStatus},
    workflow_configuration::{container_runtimes::EngineRuntimes, engine::Engine},
};

/// Boxed future, so the control can be used as a trait object.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Why a runtime could not be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The named runtime is unknown or not stopped (it works, is missing, or cannot be started
    /// from the app)
    NotStopped(String),
    /// Starting was tried and failed
    Failed(String),
}

/// The container runtime of the machine the backend runs on.
pub trait RuntimeControl: Send + Sync {
    /// The status as last checked, no new check.
    fn status(&self) -> BoxFuture<'_, RuntimeStatus>;

    /// Checks the runtime again and returns (and keeps) the new status.
    fn refresh(&self) -> BoxFuture<'_, RuntimeStatus>;

    /// Engines no usable runtime can run, as of the last check: runs of these are rejected.
    fn unavailable_engines(&self) -> Vec<Engine>;

    /// What the usable runtimes can run, as of the last check: each engine with the runtimes
    /// that can start it. `None` when this implementation cannot tell, runs are then not
    /// refused for their runtime.
    fn engine_runtimes(&self) -> Option<Vec<EngineRuntimes>> {
        None
    }

    /// Runtimes that are installed but not running or answering on this machine, as of the last
    /// check (the desktop's counterpart of the workers' probes): what a message about a missing
    /// runtime adds ("Podman is installed but not answering on 1 worker"). Empty by default.
    fn runtime_problems(&self) -> Vec<RuntimeProblem> {
        Vec::new()
    }

    /// Starts one stopped container engine and returns the status once it answers.
    ///
    /// # Arguments
    /// * `runtime` - program name of the runtime to start, `RuntimeEntry::name`
    fn start(&self, runtime: String) -> BoxFuture<'_, Result<RuntimeStatus, StartError>>;

    /// Changes the memory of the container VM, restarting it, and returns the status
    /// afterwards. The caller makes sure no run is active.
    ///
    /// # Arguments
    /// * `runtime` - program name of the runtime to change, `MemoryFix::runtime`
    /// * `mebibytes` - the new memory
    fn adjust_memory(
        &self,
        runtime: String,
        mebibytes: u64,
    ) -> BoxFuture<'_, Result<RuntimeStatus, String>>;

    /// Whether the computer is kept awake for the running workflows right now.
    fn sleep_status(&self) -> SleepStatus;
}
