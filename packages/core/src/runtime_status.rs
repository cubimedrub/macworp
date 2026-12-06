//! What the desktop shows about its container runtime, and the request to change its memory.
//! The backend of the desktop app answers with these (`/runtime`), the UI only draws them.

use serde::{Deserialize, Serialize};

use crate::workflow_configuration::{container_runtimes::ContainerRuntimeName, engine::Engine};

/// Outcome of a single container runtime check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusLevel {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusCheck {
    pub name: String,
    pub level: StatusLevel,
    pub message: String,
}

/// What the user may do about too little memory in the container VM: the limits of the slider and
/// what the change costs. Built by the platform, the UI only draws it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryFix {
    /// Runtime the change applies to (`podman`, `docker`): with several installed only this one
    /// is restarted, the others keep their own memory
    pub runtime: String,
    /// Memory the VM has now, `None` if unknown
    pub current_mebibytes: Option<u64>,
    /// Memory of the computer
    pub host_mebibytes: u64,
    /// Lowest value of the slider
    pub minimum_mebibytes: u64,
    /// Highest value of the slider
    pub maximum_mebibytes: u64,
    /// Value the slider starts at
    pub start_mebibytes: u64,
    /// Distance between two positions of the slider
    pub step_mebibytes: u64,
    /// Above this the computer gets slow, the dialog warns
    pub warning_mebibytes: u64,
    /// What the change does to the running system, shown before the user agrees
    pub impact: String,
}

impl MemoryFix {
    /// Text under the slider for the chosen value: what the VM gets and what stays for the system.
    ///
    /// # Arguments
    /// * `mebibytes` - value of the slider
    pub fn summary(&self, mebibytes: u64) -> String {
        let gigabytes = |value: u64| format!("{:.1}", value as f64 / 1024.0);
        format!(
            "{} GB for workflows, {} GB stay for your computer",
            gigabytes(mebibytes),
            gigabytes(self.host_mebibytes.saturating_sub(mebibytes))
        )
    }

    /// Where the slider starts: the memory the VM has now when it is within the slider, else the
    /// recommended start value (the VM has too little).
    pub fn initial_mebibytes(&self) -> u64 {
        match self.current_mebibytes {
            Some(current)
                if (self.minimum_mebibytes..=self.maximum_mebibytes).contains(&current) =>
            {
                current / self.step_mebibytes * self.step_mebibytes
            }
            _ => self.start_mebibytes,
        }
        .clamp(self.minimum_mebibytes, self.maximum_mebibytes)
    }

    /// Whether `mebibytes` is what the VM has already (within one slider step), nothing to restart for.
    ///
    /// # Arguments
    /// * `mebibytes` - value of the slider
    pub fn is_unchanged(&self, mebibytes: u64) -> bool {
        self.current_mebibytes
            .is_some_and(|current| current.abs_diff(mebibytes) < self.step_mebibytes)
    }

    /// Whether `mebibytes` leaves so little for the computer that it may become slow.
    ///
    /// # Arguments
    /// * `mebibytes` - value of the slider
    pub fn is_heavy(&self, mebibytes: u64) -> bool {
        mebibytes > self.warning_mebibytes
    }

    /// Whether workflows with larger tasks may still fail at `mebibytes`.
    ///
    /// # Arguments
    /// * `mebibytes` - value of the slider
    pub fn is_small(&self, mebibytes: u64) -> bool {
        mebibytes < 4 * 1024
    }
}

/// Whether the computer may go to sleep while the app runs workflows. Sleep suspends the
/// container engine and every workflow in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SleepStatus {
    /// No workflow is running, nothing to protect
    #[default]
    Idle,
    /// A workflow runs on mains power and the app keeps the computer from sleeping through
    /// inactivity. Closing the lid still puts it to sleep.
    KeepingAwake,
    /// A workflow runs on battery: the app does not keep the computer awake (heat and
    /// battery), so sleep stops the workflow
    OnBattery,
    /// A workflow runs on mains power but the system refused the request to stay awake
    Unavailable,
}

impl SleepStatus {
    /// A workflow is running, so the UI warns about sleep.
    pub fn is_running(&self) -> bool {
        !matches!(self, SleepStatus::Idle)
    }

    /// Warning for the status bar, `None` when no workflow runs.
    pub fn warning(&self) -> Option<&'static str> {
        match self {
            SleepStatus::Idle => None,
            SleepStatus::KeepingAwake => Some(
                "Keeping the computer awake while workflows run. Closing the lid or unplugging the charger lets it sleep and stops the workflows.",
            ),
            SleepStatus::OnBattery => Some(
                "On battery: do not close the lid or let the computer sleep, it would stop the running workflows. Plug in the charger to keep it awake.",
            ),
            SleepStatus::Unavailable => Some(
                "The computer could not be kept awake. Do not close the lid or let it sleep, it would stop the running workflows.",
            ),
        }
    }
}

/// A stopped container engine the app can start for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartOffer {
    /// What would be started, for the button ("Docker Desktop", "podman machine default")
    pub name: String,
    /// What starting does, in plain language
    pub impact: String,
}

/// What the check found out about one container runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeState {
    /// Answers and passed its checks
    Usable,
    /// Installed, but the engine is not running and the app can start it
    Stopped,
    /// Installed, but does not answer or failed a check, the app cannot start it
    Unreachable,
    /// The program was not found
    NotInstalled,
}

/// What a worker found out about one container runtime at start, reported with its
/// announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeProbe {
    /// The runtime
    pub runtime: ContainerRuntimeName,
    /// Its state on the worker (a worker cannot start engines, so a runtime that is installed
    /// but does not answer is `Unreachable`, never `Stopped`)
    pub state: RuntimeState,
}

/// A runtime that is installed but does not answer on some workers: the reason it is missing
/// from what they offer. Aggregated over the live workers (the local runtime on the desktop).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeProblem {
    /// The runtime that does not answer
    pub runtime: ContainerRuntimeName,
    /// How many workers found it in that state
    pub workers: usize,
}

impl RuntimeProblem {
    /// Aggregates what workers reported: every runtime with the number of workers that found it
    /// installed but not answering (`Stopped` or `Unreachable`). Runtimes that are usable or not
    /// installed are no problem. Ordered like [`ContainerRuntimeName`].
    ///
    /// # Arguments
    /// * `reports` - the probes of each live worker, one slice per worker
    pub fn aggregate<'a>(reports: impl IntoIterator<Item = &'a [RuntimeProbe]>) -> Vec<Self> {
        use strum::IntoEnumIterator;
        let reports: Vec<&[RuntimeProbe]> = reports.into_iter().collect();
        ContainerRuntimeName::iter()
            .filter_map(|runtime| {
                let workers = reports
                    .iter()
                    .filter(|probes| {
                        probes.iter().any(|probe| {
                            probe.runtime == runtime
                                && matches!(
                                    probe.state,
                                    RuntimeState::Stopped | RuntimeState::Unreachable
                                )
                        })
                    })
                    .count();
                (workers > 0).then_some(Self { runtime, workers })
            })
            .collect()
    }

    /// Sentence naming the `wanted` runtimes that are installed but not answering, to add to a
    /// message that says a workflow's runtime is missing, `None` if none of them is a problem.
    ///
    /// # Arguments
    /// * `problems` - what [`Self::aggregate`] returned
    /// * `wanted` - the runtimes the workflow allows
    pub fn note(problems: &[Self], wanted: &[ContainerRuntimeName]) -> Option<String> {
        let parts: Vec<String> = problems
            .iter()
            .filter(|problem| wanted.contains(&problem.runtime))
            .map(|problem| {
                format!(
                    "{} is installed but not answering on {}",
                    problem.runtime.display_name(),
                    if problem.workers == 1 {
                        "1 worker".to_string()
                    } else {
                        format!("{} workers", problem.workers)
                    }
                )
            })
            .collect();
        (!parts.is_empty()).then(|| format!("{}.", parts.join("; ")))
    }
}

/// One container runtime the check looked for, with its state in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEntry {
    /// Program name, also what `StartEngineRequest::runtime` names (`podman`, `docker`, `wslc`)
    pub name: String,
    /// State of the runtime
    pub state: RuntimeState,
    /// Version when usable, the reason otherwise (error text, folders searched)
    pub detail: String,
    /// What starting would do, set when the state is `Stopped`
    pub start_offer: Option<StartOffer>,
}

impl RuntimeEntry {
    /// Where to get the runtime, `None` for `wslc`, which comes with WSL.
    pub fn install_url(&self) -> Option<&'static str> {
        match self.name.as_str() {
            "podman" => Some("https://podman.io/docs/installation"),
            "docker" => Some("https://docs.docker.com/get-started/get-docker/"),
            _ => None,
        }
    }
}

/// Body of the request to start a stopped container engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartEngineRequest {
    /// Runtime to start, `RuntimeEntry::name` of an entry in the state `Stopped`
    pub runtime: String,
}

/// Why a usable runtime cannot run an engine on this host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineLimit {
    /// The engine that cannot run
    pub engine: Engine,
    /// Program name of the usable runtime that cannot run it
    pub runtime: String,
    /// Why, in plain words ("SELinux is enforcing, Apptainer cannot ...")
    pub reason: String,
}

/// Snapshot of the container runtime check of the machine the backend runs on (desktop).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeStatus {
    /// Runtime binary name, `None` if no runtime was found
    pub kind: Option<String>,
    pub version: Option<String>,
    /// `None` if the runtime does not report it
    pub rootless: Option<bool>,
    /// A runtime was found and no check failed
    pub ok: bool,
    pub checks: Vec<StatusCheck>,
    /// Engines the runtime cannot run (all of them without a runtime)
    pub unavailable_engines: Vec<Engine>,
    /// The memory of a container VM can be changed (Settings): one entry per usable runtime
    /// whose memory can be changed, in preference order, empty if the platform cannot change any
    pub memory_fixes: Vec<MemoryFix>,
    /// Every runtime the check looked for, usable or not, in preference order
    pub runtimes: Vec<RuntimeEntry>,
    /// Why usable runtimes cannot run the engines in `unavailable_engines`, for the hints
    #[serde(default)]
    pub engine_limits: Vec<EngineLimit>,
}

impl RuntimeStatus {
    /// Why `engine` cannot run and what would fix it, `None` if it can run. Built from what the
    /// check found: the usable runtimes and why each cannot run the engine, and the runtimes
    /// that could run it but are stopped, missing or not answering.
    ///
    /// # Arguments
    /// * `engine` - the engine of the workflow
    pub fn engine_hint(&self, engine: &Engine) -> Option<String> {
        if !self.unavailable_engines.contains(engine) {
            return None;
        }
        let remedies: Vec<String> = self
            .runtimes
            .iter()
            .filter(|entry| entry.state != RuntimeState::Usable)
            .filter(|entry| {
                ContainerRuntimeName::from_name(&entry.name)
                    .is_some_and(|runtime| runtime.possible_for(engine))
            })
            .map(|entry| match entry.state {
                RuntimeState::Stopped => format!("start {}", entry.name),
                RuntimeState::NotInstalled => format!("install {}", entry.name),
                _ => format!("fix {}", entry.name),
            })
            .collect();
        let remedy = remedies.join(" or ");
        let Some(kind) = &self.kind else {
            return Some(if remedy.is_empty() {
                "No container runtime available".to_string()
            } else {
                format!("No container runtime available: {remedy}")
            });
        };
        let reasons: Vec<String> = self
            .engine_limits
            .iter()
            .filter(|limit| limit.engine == *engine)
            .map(|limit| format!("{} {}", limit.runtime, limit.reason))
            .collect();
        let because = if reasons.is_empty() {
            let runtime = match &self.version {
                Some(version) => format!("{kind} {version}"),
                None => kind.clone(),
            };
            format!("{runtime} cannot run it")
        } else {
            reasons.join("; ")
        };
        Some(if remedy.is_empty() {
            format!("{engine} cannot run here: {because}")
        } else {
            format!("{engine} cannot run here: {because}. To run it: {remedy}")
        })
    }

    pub fn level(&self) -> StatusLevel {
        if self.kind.is_none() || !self.ok {
            StatusLevel::Fail
        } else if self.rootless == Some(false)
            || !self.unavailable_engines.is_empty()
            || self.checks.iter().any(|c| c.level == StatusLevel::Warn)
        {
            StatusLevel::Warn
        } else {
            StatusLevel::Ok
        }
    }

    pub fn label(&self) -> String {
        let Some(kind) = &self.kind else {
            return "No container runtime".to_string();
        };
        let mut label = kind.clone();
        if let Some(version) = &self.version {
            label.push(' ');
            label.push_str(version);
        }
        match self.rootless {
            Some(true) => label.push_str(" · rootless"),
            Some(false) => label.push_str(" · rootful"),
            None => {}
        }
        if self.ok && !self.unavailable_engines.is_empty() {
            label.push_str(" · limited");
        }
        label
    }
}

#[cfg(test)]
mod sleep_tests {
    use super::SleepStatus;

    /// Only an idle status has no warning.
    #[test]
    fn idle_has_no_warning() {
        assert!(SleepStatus::Idle.warning().is_none());
        assert!(!SleepStatus::Idle.is_running());
        for status in [
            SleepStatus::KeepingAwake,
            SleepStatus::OnBattery,
            SleepStatus::Unavailable,
        ] {
            assert!(status.warning().is_some());
            assert!(status.is_running());
        }
    }
}

/// Body of the request to change the memory of the container VM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdjustMemoryRequest {
    /// Runtime whose VM is changed, `MemoryFix::runtime` of an entry in `memory_fixes`
    pub runtime: String,
    /// New memory in mebibytes, within the limits of [`MemoryFix`]
    pub mebibytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow_configuration::engine::Engine;

    fn status(kind: Option<&str>, rootless: Option<bool>, ok: bool) -> RuntimeStatus {
        RuntimeStatus {
            kind: kind.map(str::to_string),
            version: kind.map(|_| "5.1.0".to_string()),
            rootless,
            ok,
            checks: vec![],
            unavailable_engines: vec![],
            memory_fixes: vec![],
            runtimes: vec![],
            engine_limits: vec![],
        }
    }

    fn fix() -> MemoryFix {
        MemoryFix {
            runtime: "podman".to_string(),
            current_mebibytes: Some(2048),
            host_mebibytes: 32 * 1024,
            minimum_mebibytes: 2048,
            maximum_mebibytes: 24 * 1024,
            start_mebibytes: 16 * 1024,
            step_mebibytes: 512,
            warning_mebibytes: 24 * 1024,
            impact: String::new(),
        }
    }

    /// The slider text names both shares, the warnings follow the limits.
    #[test]
    fn memory_fix_texts() {
        let fix = fix();
        assert_eq!(
            fix.summary(8 * 1024),
            "8.0 GB for workflows, 24.0 GB stay for your computer"
        );
        assert!(!fix.is_heavy(24 * 1024));
        assert!(fix.is_heavy(24 * 1024 + 512));
        assert!(fix.is_small(3 * 1024));
        // Starts at what the VM has when that fits the slider, else at the recommendation
        assert_eq!(fix.initial_mebibytes(), 2048);
        let big = MemoryFix {
            current_mebibytes: Some(16 * 1024 + 100),
            ..fix.clone()
        };
        assert_eq!(big.initial_mebibytes(), 16 * 1024);
        assert!(big.is_unchanged(16 * 1024));
        assert!(!big.is_unchanged(8 * 1024));
        let tiny = MemoryFix {
            current_mebibytes: Some(1900),
            ..fix.clone()
        };
        assert_eq!(tiny.initial_mebibytes(), 16 * 1024);
        assert!(!fix.is_small(4 * 1024));
    }

    #[test]
    fn rootless_is_ok() {
        let s = status(Some("podman"), Some(true), true);
        assert_eq!(s.level(), StatusLevel::Ok);
        assert_eq!(s.label(), "podman 5.1.0 · rootless");
    }

    #[test]
    fn rootful_warns() {
        let s = status(Some("docker"), Some(false), true);
        assert_eq!(s.level(), StatusLevel::Warn);
        assert_eq!(s.label(), "docker 5.1.0 · rootful");
    }

    #[test]
    fn warn_check_warns() {
        let mut s = status(Some("podman"), None, true);
        s.checks.push(StatusCheck {
            name: "x".into(),
            level: StatusLevel::Warn,
            message: String::new(),
        });
        assert_eq!(s.level(), StatusLevel::Warn);
        assert_eq!(s.label(), "podman 5.1.0");
    }

    #[test]
    fn missing_runtime_fails() {
        let s = status(None, None, false);
        assert_eq!(s.level(), StatusLevel::Fail);
        assert_eq!(s.label(), "No container runtime");
    }

    #[test]
    fn failed_check_with_runtime_fails() {
        assert_eq!(
            status(Some("podman"), Some(true), false).level(),
            StatusLevel::Fail
        );
    }

    #[test]
    fn limited_runtime_warns() {
        let mut s = status(Some("podman"), Some(true), true);
        s.unavailable_engines = vec![Engine::Snakemake];
        assert_eq!(s.level(), StatusLevel::Warn);
        assert_eq!(s.label(), "podman 5.1.0 · rootless · limited");
    }

    /// A probe of a runtime in the given state.
    fn probe(runtime: ContainerRuntimeName, state: RuntimeState) -> RuntimeProbe {
        RuntimeProbe { runtime, state }
    }

    /// Problems count the workers that found a runtime installed but not answering; usable and
    /// missing runtimes are none; the note names only the runtimes the workflow wants.
    #[test]
    fn problems_are_aggregated_over_workers() {
        use ContainerRuntimeName::{Docker, Podman, Wslc};
        let first = [
            probe(Podman, RuntimeState::Unreachable),
            probe(Docker, RuntimeState::Usable),
        ];
        let second = [
            probe(Podman, RuntimeState::Stopped),
            probe(Docker, RuntimeState::Usable),
        ];
        let third = [
            probe(Podman, RuntimeState::Usable),
            probe(Wslc, RuntimeState::NotInstalled),
        ];
        let problems = RuntimeProblem::aggregate([&first[..], &second[..], &third[..]]);
        assert_eq!(
            problems,
            [RuntimeProblem {
                runtime: Podman,
                workers: 2
            }]
        );
        assert_eq!(
            RuntimeProblem::note(&problems, &[Podman]).as_deref(),
            Some("Podman is installed but not answering on 2 workers.")
        );
        let one = RuntimeProblem::aggregate([&first[..]]);
        assert_eq!(
            RuntimeProblem::note(&one, &[Docker, Podman]).as_deref(),
            Some("Podman is installed but not answering on 1 worker.")
        );
        assert_eq!(RuntimeProblem::note(&problems, &[Docker]), None);
        assert!(RuntimeProblem::aggregate([]).is_empty());
    }

    /// An entry of the runtime list in the given state.
    fn entry(name: &str, state: RuntimeState) -> RuntimeEntry {
        RuntimeEntry {
            name: name.to_string(),
            state,
            detail: String::new(),
            start_offer: None,
        }
    }

    /// Without a limit the hint falls back to naming the runtime; engines that can run have none.
    #[test]
    fn engine_hint_without_details() {
        let mut s = status(Some("podman"), Some(true), true);
        s.unavailable_engines = vec![Engine::Cwl];
        assert_eq!(s.engine_hint(&Engine::Nextflow), None);
        assert_eq!(
            s.engine_hint(&Engine::Cwl).as_deref(),
            Some("CWL cannot run here: podman 5.1.0 cannot run it")
        );
    }

    /// The hint gives the reason of each usable runtime and offers the runtimes that could run
    /// the engine: stopped ones to start, missing ones to install.
    #[test]
    fn engine_hint_names_reason_and_remedy() {
        let mut s = status(Some("podman"), Some(true), true);
        s.unavailable_engines = vec![Engine::Snakemake];
        s.runtimes = vec![
            entry("podman", RuntimeState::Usable),
            entry("docker", RuntimeState::Stopped),
        ];
        s.engine_limits = vec![EngineLimit {
            engine: Engine::Snakemake,
            runtime: "podman".into(),
            reason: "cannot run it while SELinux is enforcing".into(),
        }];
        assert_eq!(
            s.engine_hint(&Engine::Snakemake).as_deref(),
            Some(
                "Snakemake cannot run here: podman cannot run it while SELinux is enforcing. To run it: start docker"
            )
        );
        s.runtimes[1] = entry("docker", RuntimeState::NotInstalled);
        assert!(
            s.engine_hint(&Engine::Snakemake)
                .unwrap()
                .ends_with("To run it: install docker")
        );
        // A usable Docker is no remedy, and wslc cannot run Snakemake anyway
        s.runtimes = vec![
            entry("podman", RuntimeState::Usable),
            entry("wslc", RuntimeState::NotInstalled),
        ];
        assert!(
            !s.engine_hint(&Engine::Snakemake)
                .unwrap()
                .contains("To run it")
        );
    }

    /// With no usable runtime the hint says which to start or install, Docker or Podman for
    /// every engine, wslc only for plain containers.
    #[test]
    fn engine_hint_without_a_runtime() {
        let mut none = RuntimeStatus {
            unavailable_engines: Engine::all(),
            ..status(None, None, false)
        };
        assert_eq!(
            none.engine_hint(&Engine::Container).as_deref(),
            Some("No container runtime available")
        );
        none.runtimes = vec![
            entry("podman", RuntimeState::Stopped),
            entry("docker", RuntimeState::NotInstalled),
            entry("wslc", RuntimeState::NotInstalled),
        ];
        assert_eq!(
            none.engine_hint(&Engine::Nextflow).as_deref(),
            Some("No container runtime available: start podman or install docker")
        );
        assert_eq!(
            none.engine_hint(&Engine::Container).as_deref(),
            Some("No container runtime available: start podman or install docker or install wslc")
        );
    }
}
