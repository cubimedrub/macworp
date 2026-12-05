use std::{fmt, path::Path, sync::Arc};

use clap::ValueEnum;
use macworp_core::workflow_configuration::engine::Engine;
use strum::IntoEnumIterator;
use thiserror::Error;

use crate::{
    log_proxy::{HostAccess, ProgressReceiver},
    selinux::DirectoryLabel,
};

use super::runtime::{
    CliRuntime, ContainerRuntime, Error as RuntimeError, RuntimeInfo, RuntimeKind,
};
use super::sharing::SharedFolders;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum RuntimePreference {
    /// Every usable runtime (podman, docker, on Windows wslc); each engine runs on the first one that supports it
    #[default]
    Auto,
    Podman,
    Docker,
    /// WSL Containers, can only run `Container` workflows
    Wslc,
}

impl RuntimePreference {
    /// The runtimes this preference allows, in order of preference.
    pub fn kinds(self) -> Vec<RuntimeKind> {
        match self {
            #[cfg(windows)]
            Self::Auto => vec![RuntimeKind::Podman, RuntimeKind::Docker, RuntimeKind::Wslc],
            #[cfg(not(windows))]
            Self::Auto => vec![RuntimeKind::Podman, RuntimeKind::Docker],
            Self::Podman => vec![RuntimeKind::Podman],
            Self::Docker => vec![RuntimeKind::Docker],
            Self::Wslc => vec![RuntimeKind::Wslc],
        }
    }

    /// The runtime this preference forces, `None` for [`Self::Auto`].
    pub fn forced(self) -> Option<RuntimeKind> {
        match self {
            Self::Auto => None,
            Self::Podman => Some(RuntimeKind::Podman),
            Self::Docker => Some(RuntimeKind::Docker),
            Self::Wslc => Some(RuntimeKind::Wslc),
        }
    }

    fn candidates(self) -> Vec<Arc<dyn ContainerRuntime>> {
        self.kinds()
            .into_iter()
            .map(|kind| Arc::new(CliRuntime::new(kind)) as Arc<dyn ContainerRuntime>)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    pub message: String,
}

#[derive(Debug, Error)]
#[error("{0}")]
pub struct Error(String);

/// A container runtime that passed its checks, with what it reported about itself.
#[derive(Debug, Clone)]
pub struct UsableRuntime {
    /// The runtime, ready to start containers
    pub runtime: Arc<dyn ContainerRuntime>,
    /// Version, rootless state and socket as the runtime reported them
    pub info: RuntimeInfo,
}

/// What the probe found out about one runtime candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateState {
    /// The runtime answers and passed its checks, with its version
    Usable {
        /// Version as the runtime reported it
        version: String,
    },
    /// The program was not found on `PATH`
    NotInstalled {
        /// Program name searched for
        binary: String,
        /// `PATH` the search used, `None` if the variable is not set
        searched: Option<String>,
    },
    /// The program exists but the runtime does not answer or failed a check (stopped machine,
    /// daemon not running, version too old)
    Unreachable {
        /// Why, in the runtime's own words
        reason: String,
    },
}

/// One runtime candidate and what the probe made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Which runtime
    pub kind: RuntimeKind,
    /// Its state
    pub state: CandidateState,
}

/// Result of probing the host for usable container runtimes.
#[derive(Debug)]
pub struct DoctorReport {
    /// Everything the probe found, one line per check
    pub checks: Vec<Check>,
    /// Usable runtimes in preference order (podman, docker, wslc)
    pub runtimes: Vec<UsableRuntime>,
    /// Every candidate that was probed, usable or not, in preference order
    pub candidates: Vec<Candidate>,
}

impl DoctorReport {
    /// Adds the `selinux-labels` check for a directory MAcWorP keeps its data in (the storage
    /// root): on an enforcing host, containers the engine starts itself need it labelled
    /// `container_file_t`. Nothing is added when SELinux does not enforce or no runtime is usable.
    ///
    /// # Arguments
    /// * `directory` - The directory to check
    pub fn check_label_of(&mut self, directory: &Path) {
        let label = DirectoryLabel::of(directory);
        let current = label.current();
        let check = self.label_check(crate::executors::selinux_enforcing(), directory, current);
        self.checks.extend(check);
    }

    /// Adds the `shared-folders` check: on macOS the containers run in a VM that sees only some
    /// folders, a folder of MAcWorP outside them fails at the first run with a confusing mount
    /// error. One check per usable runtime that reports its shared folders; nothing is added
    /// where the VM sees everything.
    ///
    /// # Arguments
    /// * `folders` - what MAcWorP keeps on disk, name for the message and path
    pub async fn check_shared_folders(&mut self, folders: &[(String, std::path::PathBuf)]) {
        let Some(home) = directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf())
        else {
            return;
        };
        let infos: Vec<&RuntimeInfo> = self.runtimes.iter().map(|usable| &usable.info).collect();
        let found = SharedFolders::detect_all(&infos, &home).await;
        // In preference order, one check per runtime that reports its shared folders
        let checks: Vec<Check> = self
            .runtimes
            .iter()
            .filter_map(|usable| found.get(&usable.info.kind))
            .map(|shared| Self::shared_folders_check(shared, folders))
            .collect();
        self.checks.extend(checks);
    }

    /// The `shared-folders` check for known shared folders.
    ///
    /// # Arguments
    /// * `shared` - what the VM sees
    /// * `folders` - what MAcWorP keeps on disk, name for the message and path
    fn shared_folders_check(
        shared: &SharedFolders,
        folders: &[(String, std::path::PathBuf)],
    ) -> Check {
        let name = "shared-folders".to_string();
        let missing: Vec<String> = folders
            .iter()
            .filter(|(_, path)| !shared.covers(path))
            .map(|(label, path)| format!("{label} (`{}`)", path.display()))
            .collect();
        if missing.is_empty() {
            return Check {
                name,
                status: CheckStatus::Ok,
                message: format!("{} shares the folders MAcWorP uses", shared.owner()),
            };
        }
        Check {
            name,
            status: CheckStatus::Warn,
            message: format!(
                "{} does not share {}: runs that need those folders fail to start. To fix it, {}",
                shared.owner(),
                missing.join(", "),
                shared.fix()
            ),
        }
    }

    /// The `selinux-labels` check, see [`Self::check_label_of`].
    ///
    /// # Arguments
    /// * `enforcing` - see [`crate::executors::selinux_enforcing`]
    /// * `directory` - The directory checked
    /// * `current` - Its label, `None` if unreadable
    fn label_check(
        &self,
        enforcing: bool,
        directory: &Path,
        current: Option<String>,
    ) -> Option<Check> {
        if !enforcing || self.runtimes.is_empty() {
            return None;
        }
        let name = "selinux-labels".to_string();
        let shown = directory.display();
        Some(match current {
            Some(label) if DirectoryLabel::allows_containers(&label) => Check {
                name,
                status: CheckStatus::Ok,
                message: format!("`{shown}` is labelled {label}"),
            },
            Some(label) => Check {
                name,
                status: CheckStatus::Warn,
                message: format!(
                    "`{shown}` is labelled {label}: containers started by the engine itself (CWL tool containers, Nextflow tasks) cannot use their bind mounts. Label the directory for containers (nothing else is changed): {}",
                    DirectoryLabel::of(directory).admin_command()
                ),
            },
            None => Check {
                name,
                status: CheckStatus::Warn,
                message: format!("the SELinux label of `{shown}` cannot be read"),
            },
        })
    }

    /// Notice that engine containers run without SELinux confinement, `None` when SELinux does
    /// not enforce or no runtime is usable. Without the option every bind mount would be denied.
    ///
    /// # Arguments
    /// * `enforcing` - see [`crate::executors::selinux_enforcing`]
    fn selinux_check(&self, enforcing: bool) -> Option<Check> {
        if !enforcing || self.runtimes.is_empty() {
            return None;
        }
        Some(Check {
            name: "selinux".to_string(),
            status: CheckStatus::Warn,
            message: "SELinux is enforcing. Workflows run, but the engines (Nextflow, CWL) start their own task containers, and those can only read project folders labelled `container_file_t`; a folder in your home directory is not, and such a run fails with a confusing path error. MAcWorP warns in the run log when a project folder needs the label and shows the one command that fixes it (`chcon -R -t container_file_t '<folder>'`). Engine containers themselves run with `--security-opt label=disable`; other containers and the host stay confined. See the `selinux-labels` check for the folders MAcWorP owns".to_string(),
        })
    }

    /// Warns when a usable runtime runs as root. The worker builds the images of uploaded
    /// workflows from their `Dockerfile` (ADR 0007), which is code of the workflow's author with
    /// network access; on a rootful daemon a build escape or a privileged `RUN` is root on the
    /// host, rootless runtimes confine it to the worker's user. `None` when every runtime is
    /// rootless or does not report it.
    pub fn build_check(&self) -> Option<Check> {
        let rootful: Vec<String> = self
            .runtimes
            .iter()
            .filter(|usable| usable.info.rootless == Some(false))
            .map(|usable| usable.info.kind.to_string())
            .collect();
        if rootful.is_empty() {
            return None;
        }
        Some(Check {
            name: "image-builds".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "{} runs as root and builds the Dockerfiles of uploaded workflows: their build steps then run with root-level access to the host. Use a rootless runtime on servers where users upload workflows",
                rootful.join(" and ")
            ),
        })
    }

    /// At least one runtime is usable. Warnings do not fail.
    pub fn is_ok(&self) -> bool {
        !self.runtimes.is_empty()
    }

    /// The per-run runtime choice over everything this probe found.
    ///
    /// # Arguments
    /// * `preference` - the worker setting; a forced runtime is the only candidate
    pub fn selection(&self, preference: RuntimePreference) -> super::RuntimeSelection {
        super::RuntimeSelection::new(self.candidates.clone(), preference.forced())
    }

    /// The usable runtime that runs `engine`: the first in preference order that supports it.
    pub fn runtime_for(&self, engine: &Engine) -> Option<&UsableRuntime> {
        self.runtimes
            .iter()
            .find(|usable| usable.runtime.supports_engine(engine))
    }

    /// Engines no usable runtime can run (all of them if there is no runtime).
    pub fn unavailable_engines(&self) -> Vec<Engine> {
        Engine::iter()
            .filter(|engine| self.runtime_for(engine).is_none())
            .collect()
    }

    /// The usable runtimes with the per-run selection, or the report as error if none is usable.
    ///
    /// # Arguments
    /// * `preference` - the worker setting; a forced runtime is the only candidate
    pub fn into_runtime_set(
        self,
        preference: RuntimePreference,
    ) -> Result<super::RuntimeSet, Error> {
        let selection = self.selection(preference);
        let runtimes = self.into_runtimes()?;
        Ok(super::RuntimeSet {
            runtimes,
            selection,
        })
    }

    /// The usable runtimes in preference order, or the report as error if there is none.
    pub fn into_runtimes(self) -> Result<Vec<Arc<dyn ContainerRuntime>>, Error> {
        if self.is_ok() {
            Ok(self
                .runtimes
                .into_iter()
                .map(|usable| usable.runtime)
                .collect())
        } else {
            Err(Error(self.to_string()))
        }
    }
}

impl fmt::Display for DoctorReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, check) in self.checks.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            let tag = match check.status {
                CheckStatus::Ok => "ok",
                CheckStatus::Warn => "warn",
                CheckStatus::Fail => "FAIL",
            };
            write!(f, "[{tag}] {}: {}", check.name, check.message)?;
        }
        Ok(())
    }
}

/// Minimum supported (major, minor) per runtime. wslc is unchecked: its version scheme is
/// not documented and it ships with WSL.
fn min_version(kind: RuntimeKind) -> Option<(u64, u64)> {
    match kind {
        RuntimeKind::Podman => Some((4, 0)),
        RuntimeKind::Docker => Some((20, 10)),
        RuntimeKind::Wslc => None,
    }
}

fn parse_version(version: &str) -> Option<(u64, u64)> {
    let mut parts = version.trim_start_matches('v').split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.split(['-', '+']).next()?.parse().ok()?;
    Some((major, minor))
}

fn hint(kind: RuntimeKind, error: &RuntimeError) -> String {
    match (error, kind) {
        (RuntimeError::NotFound(_), RuntimeKind::Wslc) => {
            format!(
                "{error}; install or update WSL (`wsl --update`, needs WSL 2.9.3 or newer); wslc exists on Windows only"
            )
        }
        (RuntimeError::NotFound(_), _) => {
            format!("{error}; install {kind} (podman preferred, rootless)")
        }
        (_, RuntimeKind::Podman) => format!(
            "{error}; check that podman works for your user (`podman info`), on macOS/Windows run `podman machine start`"
        ),
        (_, RuntimeKind::Docker) => {
            format!(
                "{error}; check that the docker daemon is running and reachable (`docker info`)"
            )
        }
        (_, RuntimeKind::Wslc) => {
            format!(
                "{error}; check that WSL containers work (`wsl --update`, needs WSL 2.9.3 or newer)"
            )
        }
    }
}

/// Probes the host for a usable runtime according to `preference`.
pub async fn doctor(preference: RuntimePreference) -> DoctorReport {
    doctor_with(preference.candidates()).await
}

/// Like [`doctor`] with explicit candidates, in order of preference. Every candidate is
/// probed; all usable ones are kept.
pub async fn doctor_with(candidates: Vec<Arc<dyn ContainerRuntime>>) -> DoctorReport {
    let mut checks = Vec::new();
    let mut runtimes = Vec::new();
    let mut probed = Vec::new();
    // Failed candidates only warn as long as another one works, decided at the end.
    let mut failed_indices = Vec::new();

    for runtime in candidates {
        let kind = runtime.kind();
        match runtime.info().await {
            Err(error) => {
                let state = match &error {
                    RuntimeError::NotFound(binary) => CandidateState::NotInstalled {
                        binary: binary.clone(),
                        searched: std::env::var("PATH").ok(),
                    },
                    other => CandidateState::Unreachable {
                        reason: other.to_string(),
                    },
                };
                probed.push(Candidate { kind, state });
                failed_indices.push(checks.len());
                checks.push(Check {
                    name: kind.to_string(),
                    status: CheckStatus::Fail,
                    message: hint(kind, &error),
                });
            }
            Ok(info) => {
                let own = checks_for(&info);
                if let Some(failed) = own.iter().find(|check| check.status == CheckStatus::Fail) {
                    probed.push(Candidate {
                        kind,
                        state: CandidateState::Unreachable {
                            reason: failed.message.clone(),
                        },
                    });
                    failed_indices.extend(checks.len()..checks.len() + own.len());
                } else {
                    probed.push(Candidate {
                        kind,
                        state: CandidateState::Usable {
                            version: info.version.clone(),
                        },
                    });
                    runtimes.push(UsableRuntime { runtime, info });
                }
                checks.extend(own);
            }
        }
    }

    if checks.is_empty() {
        checks.push(Check {
            name: "runtime".to_string(),
            status: CheckStatus::Fail,
            message: "no container runtime candidate configured".to_string(),
        });
    }
    if !runtimes.is_empty() {
        for index in failed_indices {
            if checks[index].status == CheckStatus::Fail {
                checks[index].status = CheckStatus::Warn;
            }
        }
    }

    let mut report = DoctorReport {
        checks,
        runtimes,
        candidates: probed,
    };
    let engines = report.engines_check();
    let apparmor = report
        .apparmor_check(
            host_restricts_userns(),
            crate::executors::snakemake::apparmor_profile().as_deref(),
            &crate::executors::snakemake::image(),
        )
        .await;
    let progress = report
        .progress_check(&crate::executors::nextflow::image())
        .await;
    let selinux = report.selinux_check(crate::executors::selinux_enforcing());
    let builds = report.build_check();
    report
        .checks
        .extend([engines, apparmor, selinux, builds].into_iter().flatten());
    report.checks.extend(progress);
    report
}

/// Whether the host restricts unprivileged user namespaces through AppArmor (Ubuntu 24.04+),
/// `None` where the setting does not exist (other kernels, other platforms).
fn host_restricts_userns() -> Option<bool> {
    let value =
        std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").ok()?;
    Some(value.trim() == "1")
}

impl DoctorReport {
    /// The usable Docker runtime, which can run Snakemake whenever a workflow needs or chooses
    /// it (Podman is preferred where it runs Snakemake too, but a run is free to pick Docker),
    /// `None` without Docker (the AppArmor profile only concerns Docker).
    fn docker_for_snakemake(&self) -> Option<&UsableRuntime> {
        self.runtimes
            .iter()
            .find(|usable| usable.info.kind == RuntimeKind::Docker)
            .filter(|usable| usable.runtime.supports_engine(&Engine::Snakemake))
    }

    /// AppArmor check for Snakemake on Docker: warns when the host restricts user namespaces and
    /// no profile is configured, and when a configured profile is not loaded (found by starting
    /// a throwaway container with it). `None` if nothing is wrong or nothing applies.
    ///
    /// # Arguments
    /// * `restricts_userns` - see [`host_restricts_userns`]
    /// * `profile` - the configured profile, see `snakemake::apparmor_profile`
    /// * `image` - engine image the probe container starts from
    async fn apparmor_check(
        &self,
        restricts_userns: Option<bool>,
        profile: Option<&str>,
        image: &str,
    ) -> Option<Check> {
        let docker = self.docker_for_snakemake()?;
        match profile {
            None => Self::apparmor_missing_check(restricts_userns),
            Some(profile) => Some(Self::apparmor_probe(&*docker.runtime, profile, image).await),
        }
    }

    /// Warning for a restricted host without a configured profile, Apptainer in the engine
    /// container then fails with `Failed to set mount propagation`.
    ///
    /// # Arguments
    /// * `restricts_userns` - see [`host_restricts_userns`]
    fn apparmor_missing_check(restricts_userns: Option<bool>) -> Option<Check> {
        if restricts_userns != Some(true) {
            return None;
        }
        Some(Check {
            name: "apparmor".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "this host restricts unprivileged user namespaces and Snakemake can run on docker: load docker/apparmor-macworp-snakemake (`sudo apparmor_parser -r -W docker/apparmor-macworp-snakemake`) and set {}=macworp-snakemake, or Snakemake container rules fail",
                crate::executors::snakemake::APPARMOR_PROFILE_VARIABLE
            ),
        })
    }

    /// Starts a container under `profile` to see whether Docker accepts it (it refuses a profile
    /// that is not loaded). Needs the engine image locally: without it nothing is verified.
    ///
    /// # Arguments
    /// * `runtime` - the Docker runtime
    /// * `profile` - name of the configured AppArmor profile
    /// * `image` - engine image the probe container starts from
    async fn apparmor_probe(runtime: &dyn ContainerRuntime, profile: &str, image: &str) -> Check {
        let name = "apparmor".to_string();
        let args = [
            "--pull",
            "never",
            "--security-opt",
            &format!("apparmor={profile}"),
            "--entrypoint",
            "true",
            image,
        ]
        .map(String::from)
        .to_vec();
        match runtime.probe_container(args).await {
            Ok(()) => Check {
                name,
                status: CheckStatus::Ok,
                message: format!("AppArmor profile `{profile}` is loaded"),
            },
            Err(RuntimeError::Failed { stderr, .. })
                if stderr.contains("No such image") || stderr.contains("Unable to find image") =>
            {
                Check {
                    name,
                    status: CheckStatus::Ok,
                    message: format!(
                        "AppArmor profile `{profile}` not verified, engine image `{image}` is not available locally"
                    ),
                }
            }
            Err(error) => Check {
                name,
                status: CheckStatus::Warn,
                message: format!(
                    "docker cannot start a container with AppArmor profile `{profile}`, Snakemake container rules will fail: {error}; load it with `sudo apparmor_parser -r -W docker/apparmor-macworp-snakemake`"
                ),
            },
        }
    }

    /// Checks that an engine container reaches the worker's progress receiver. Nextflow and
    /// Snakemake report through it; when a firewall drops the connection (Windows asks once per
    /// program and blocks until answered, firewalld and similar on Linux) the engine blocks on
    /// its first report and the run hangs without output. A receiver is started for the check
    /// and a throwaway container connects to it, once per usable runtime since each reaches the
    /// host its own way. Empty when no usable runtime runs such an engine.
    ///
    /// # Arguments
    /// * `image` - engine image the probe container starts from, needs `bash`
    async fn progress_check(&self, image: &str) -> Vec<Check> {
        let mut checks = Vec::new();
        for usable in self
            .runtimes
            .iter()
            .filter(|usable| usable.runtime.supports_engine(&Engine::Nextflow))
        {
            checks.extend(Self::progress_check_of(usable, image).await);
        }
        checks
    }

    /// [`Self::progress_check`] for one runtime, `None` if it runs no engine that reports
    /// progress.
    ///
    /// # Arguments
    /// * `usable` - the runtime whose containers connect to the receiver
    /// * `image` - engine image the probe container starts from, needs `bash`
    async fn progress_check_of(usable: &UsableRuntime, image: &str) -> Option<Check> {
        let access = HostAccess::for_runtime(usable.info.kind)?;
        let name = format!("progress-receiver ({})", usable.info.kind);
        let receiver = match ProgressReceiver::start(access.clone()).await {
            Ok(receiver) => receiver,
            Err(error) => {
                return Some(Check {
                    name,
                    status: CheckStatus::Warn,
                    message: format!("cannot listen for engine progress, runs show none: {error}"),
                });
            }
        };
        let mut args = access.run_args.clone();
        args.extend(
            [
                "--pull",
                "never",
                "--entrypoint",
                "timeout",
                image,
                "5",
                "bash",
                "-c",
            ]
            .map(String::from),
        );
        args.push(format!(
            "exec 3<>/dev/tcp/{}/{}",
            access.host,
            receiver.port()
        ));
        Some(match usable.runtime.probe_container(args).await {
            Ok(()) => Check {
                name,
                status: CheckStatus::Ok,
                message: format!("engine containers reach the worker via {}", access.host),
            },
            Err(RuntimeError::Failed { stderr, .. })
                if stderr.contains("No such image")
                    || stderr.contains("Unable to find image")
                    || stderr.contains("image not known") =>
            {
                Check {
                    name,
                    status: CheckStatus::Ok,
                    message: format!(
                        "connection from engine containers not verified, engine image `{image}` is not available locally"
                    ),
                }
            }
            Err(error) => Check {
                name,
                status: CheckStatus::Warn,
                message: format!(
                    "a container cannot connect to the worker on {}:{}: Nextflow and Snakemake runs would hang without progress. Allow the worker program through the firewall (Windows: answer the firewall prompt with Allow, or add an inbound rule for the program; Linux: allow the container network, e.g. `firewall-cmd --zone=trusted --add-interface=podman0`): {error}",
                    access.host,
                    receiver.port()
                ),
            },
        })
    }

    /// Warning naming the engines no usable runtime can run, `None` if all can run.
    fn engines_check(&self) -> Option<Check> {
        if !self.is_ok() {
            return None;
        }
        let unavailable: Vec<String> = self
            .unavailable_engines()
            .iter()
            .map(|engine| engine.to_string())
            .collect();
        if unavailable.is_empty() {
            return None;
        }
        let kinds: Vec<String> = self
            .runtimes
            .iter()
            .map(|usable| usable.info.kind.to_string())
            .collect();
        let hint = if kinds.iter().any(|kind| kind == "podman") {
            "install docker"
        } else {
            "install podman or docker"
        };
        Some(Check {
            name: "engines".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "{} cannot run {} workflows, {hint} for those",
                kinds.join(" and "),
                unavailable.join(", ")
            ),
        })
    }
}

/// Whether engine containers can reach the runtime's API socket, which Nextflow, Snakemake and
/// CWL need to start their tool containers. `None` for runtimes without engine support.
///
/// # Arguments
/// * `info` - What the runtime reported about itself
fn socket_check(info: &RuntimeInfo) -> Option<Check> {
    let kind = info.kind;
    if !kind.supports_engine(&Engine::Nextflow) {
        return None;
    }
    let name = "socket".to_string();
    if let Some(address) = &info.unsupported_socket {
        return Some(Check {
            name,
            status: CheckStatus::Warn,
            message: format!(
                "{kind} listens on `{address}`, which cannot be mounted into an engine container: only Container workflows can run. Use {kind} inside Linux (WSL) or a runtime with a Unix socket"
            ),
        });
    }
    if info.socket_exists == Some(false) {
        let hint = match kind {
            RuntimeKind::Podman => {
                "; start it with `systemctl --user enable --now podman.socket` (`podman system service` works for one session)"
            }
            _ => "",
        };
        return Some(Check {
            name,
            status: CheckStatus::Warn,
            message: format!(
                "the {kind} API socket {} does not exist, engines cannot start tool containers{hint}",
                info.socket
                    .as_deref()
                    .map_or_else(String::new, |path| format!("`{}`", path.display()))
            ),
        });
    }
    Some(Check {
        name,
        status: CheckStatus::Ok,
        message: match &info.socket {
            Some(path) => format!("API socket `{}`", path.display()),
            None => format!("{kind} socket mounted from its default location"),
        },
    })
}

/// Memory below which a runtime VM gets a warning: the engine container itself (JVM of
/// Nextflow, Toil, Snakemake) needs about 1 GiB and tool containers come on top.
const MIN_VM_MEMORY_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Warns when the VM that runs the containers (podman machine, Docker Desktop, WSL2) has little
/// memory: containers are killed when it runs out (exit code 137), the host's memory does not
/// count. Nothing is changed for the user, the check names the setting.
///
/// # Arguments
/// * `info` - What the runtime reported about itself
/// * `vm` - Whether the runtime runs in a VM on this host (macOS and Windows), `false` on Linux
///   where containers can use the host's memory
/// * `windows` - Whether the host is Windows, where the WSL2 backend is limited by `.wslconfig`
fn memory_check(info: &RuntimeInfo, vm: bool, windows: bool) -> Option<Check> {
    let bytes = info.memory_bytes?;
    if !vm || info.kind == RuntimeKind::Wslc {
        return None;
    }
    let name = "memory".to_string();
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if bytes >= MIN_VM_MEMORY_BYTES {
        return Some(Check {
            name,
            status: CheckStatus::Ok,
            message: format!("{gib:.1} GiB available to containers"),
        });
    }
    let kind = info.kind;
    let fix = match (kind, windows) {
        (_, true) => {
            "with the WSL2 backend set `memory=8GB` under `[wsl2]` in `%UserProfile%\\.wslconfig` and run `wsl --shutdown` (MAcWorP never writes that file)"
        }
        (RuntimeKind::Docker, false) => "raise Settings > Resources > Memory in Docker Desktop",
        (_, false) => {
            "`podman machine stop`, `podman machine set --memory 8192`, `podman machine start`"
        }
    };
    Some(Check {
        name,
        status: CheckStatus::Warn,
        message: format!(
            "{kind} has only {gib:.1} GiB for containers, workflows with larger tasks are killed (exit code 137). At least {} GiB is recommended: {fix}",
            MIN_VM_MEMORY_BYTES / (1024 * 1024 * 1024)
        ),
    })
}

fn checks_for(info: &RuntimeInfo) -> Vec<Check> {
    let kind = info.kind;
    let mut checks = vec![Check {
        name: kind.to_string(),
        status: CheckStatus::Ok,
        message: format!("reachable, version {}", info.version),
    }];

    if let Some((min_major, min_minor)) = min_version(kind) {
        checks.push(match parse_version(&info.version) {
            Some(version) if version >= (min_major, min_minor) => Check {
                name: "version".to_string(),
                status: CheckStatus::Ok,
                message: format!("{} >= {min_major}.{min_minor}", info.version),
            },
            Some(_) => Check {
                name: "version".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "{kind} {} is too old, need >= {min_major}.{min_minor}",
                    info.version
                ),
            },
            None => Check {
                name: "version".to_string(),
                status: CheckStatus::Warn,
                message: format!("unable to parse version `{}`", info.version),
            },
        });
    }

    if let Some(check) = socket_check(info) {
        checks.push(check);
    }

    checks.extend(memory_check(
        info,
        cfg!(any(windows, target_os = "macos")),
        cfg!(windows),
    ));

    checks.push(match info.rootless {
        Some(true) => Check {
            name: "rootless".to_string(),
            status: CheckStatus::Ok,
            message: "runtime runs rootless".to_string(),
        },
        Some(false) => Check {
            name: "rootless".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "{kind} runs as root; mounting its socket into engine containers is root-equivalent, prefer rootless podman/docker"
            ),
        },
        None => Check {
            name: "rootless".to_string(),
            status: CheckStatus::Ok,
            message: format!("{kind} does not report whether it runs rootless"),
        },
    });

    checks
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::container_runtime::runtime::BoxFuture;

    /// Marker error text that makes `Mock::info` answer `NotFound`
    const NOT_FOUND: &str = "<not found>";

    #[derive(Debug)]
    struct Mock {
        kind: RuntimeKind,
        result: Result<RuntimeInfo, String>,
        /// Outcome of `probe_container`, error = stderr
        probe: Result<(), String>,
    }

    impl Mock {
        fn ok(kind: RuntimeKind, version: &str, rootless: bool) -> Arc<dyn ContainerRuntime> {
            Arc::new(Self {
                kind,
                result: Ok(RuntimeInfo {
                    kind,
                    version: version.to_string(),
                    rootless: Some(rootless),
                    storage_root: None,
                    socket: None,
                    socket_exists: None,
                    unsupported_socket: None,
                    memory_bytes: None,
                }),
                probe: Ok(()),
            })
        }

        fn not_found(kind: RuntimeKind) -> Arc<dyn ContainerRuntime> {
            Arc::new(Self {
                kind,
                result: Err(NOT_FOUND.to_string()),
                probe: Ok(()),
            })
        }

        fn down(kind: RuntimeKind) -> Arc<dyn ContainerRuntime> {
            Arc::new(Self {
                kind,
                result: Err("daemon unreachable".to_string()),
                probe: Ok(()),
            })
        }
    }

    impl ContainerRuntime for Mock {
        fn kind(&self) -> RuntimeKind {
            self.kind
        }
        fn binary(&self) -> &Path {
            Path::new("mock")
        }
        fn info(&self) -> BoxFuture<'_, Result<RuntimeInfo, RuntimeError>> {
            let result = match &self.result {
                Ok(info) => Ok(info.clone()),
                Err(stderr) if stderr == NOT_FOUND => {
                    Err(RuntimeError::NotFound("mock".to_string()))
                }
                Err(stderr) => Err(RuntimeError::Failed {
                    binary: PathBuf::from("mock").display().to_string(),
                    status: "exit status: 1".to_string(),
                    stderr: stderr.clone(),
                }),
            };
            Box::pin(async move { result })
        }
        fn probe_container(&self, _args: Vec<String>) -> BoxFuture<'_, Result<(), RuntimeError>> {
            let result = self.probe.clone().map_err(|stderr| RuntimeError::Failed {
                binary: "mock".to_string(),
                status: "exit status: 125".to_string(),
                stderr,
            });
            Box::pin(async move { result })
        }
    }

    #[tokio::test]
    async fn candidates_tell_stopped_from_missing_from_usable() {
        let report = doctor_with(vec![
            Mock::down(RuntimeKind::Podman),
            Mock::ok(RuntimeKind::Docker, "27.1.1", true),
            Mock::not_found(RuntimeKind::Wslc),
        ])
        .await;
        let states: Vec<_> = report
            .candidates
            .iter()
            .map(|candidate| (candidate.kind, candidate.state.clone()))
            .collect();
        assert_eq!(states.len(), 3);
        assert!(matches!(
            &states[0],
            (RuntimeKind::Podman, CandidateState::Unreachable { reason }) if reason.contains("daemon unreachable")
        ));
        assert_eq!(
            states[1],
            (
                RuntimeKind::Docker,
                CandidateState::Usable {
                    version: "27.1.1".to_string()
                }
            )
        );
        assert!(matches!(
            &states[2],
            (RuntimeKind::Wslc, CandidateState::NotInstalled { binary, .. }) if binary == "mock"
        ));
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("5.2.1"), Some((5, 2)));
        assert_eq!(parse_version("v4.9.3-dev"), Some((4, 9)));
        assert_eq!(parse_version("27.1.1"), Some((27, 1)));
        assert_eq!(parse_version("dev"), None);
    }

    #[tokio::test]
    async fn rootless_podman_is_ok() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Podman, "5.2.1", true)]).await;
        assert!(report.is_ok());
        // only the engines check warns (Snakemake is Docker-only), and the notice of an enforcing
        // SELinux host
        assert!(
            report.checks.iter().all(|c| c.status == CheckStatus::Ok
                || ["engines", "selinux"].contains(&c.name.as_str()))
        );
        assert!(report.into_runtimes().is_ok());
    }

    /// The SELinux notice shows only when SELinux enforces and a runtime is usable.
    #[tokio::test]
    async fn selinux_notice_needs_enforcing_and_a_runtime() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Docker, "27.1.1", true)]).await;
        let notice = report.selinux_check(true).unwrap();
        assert_eq!(notice.status, CheckStatus::Warn);
        assert!(notice.message.contains("label=disable"));
        assert!(report.selinux_check(false).is_none());
        let none = doctor_with(vec![]).await;
        assert!(none.selinux_check(true).is_none());
    }

    /// The label check passes for `container_file_t`, warns with the administrator command for
    /// any other or unreadable label and is silent without enforcement.
    #[tokio::test]
    async fn directory_label_check_needs_container_type() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Docker, "27.1.1", true)]).await;
        let dir = Path::new("/srv/macworp");
        let check = |enforcing, label: Option<&str>| {
            report.label_check(enforcing, dir, label.map(str::to_string))
        };
        let ok = check(true, Some("system_u:object_r:container_file_t:s0")).unwrap();
        assert_eq!(ok.status, CheckStatus::Ok);
        let home = check(true, Some("unconfined_u:object_r:user_home_t:s0")).unwrap();
        assert_eq!(home.status, CheckStatus::Warn);
        assert!(home.message.contains("semanage fcontext"));
        assert_eq!(check(true, None).unwrap().status, CheckStatus::Warn);
        assert!(check(false, None).is_none());
        let none = doctor_with(vec![]).await;
        assert!(none.label_check(true, dir, None).is_none());
    }

    #[tokio::test]
    async fn rootful_docker_warns_but_passes() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Docker, "27.1.1", false)]).await;
        assert!(report.is_ok());
        assert!(report.checks.iter().any(|c| c.status == CheckStatus::Warn));
    }

    /// Builds of uploaded workflows warn on a rootful runtime only, and name it.
    #[tokio::test]
    async fn rootful_runtime_gets_an_image_build_warning() {
        let rootless = doctor_with(vec![Mock::ok(RuntimeKind::Podman, "5.0.0", true)]).await;
        assert!(rootless.build_check().is_none());
        let rootful = doctor_with(vec![
            Mock::ok(RuntimeKind::Podman, "5.0.0", true),
            Mock::ok(RuntimeKind::Docker, "27.1.1", false),
        ])
        .await;
        let check = rootful.build_check().unwrap();
        assert_eq!(check.status, CheckStatus::Warn);
        assert!(check.message.starts_with("docker runs as root"));
        // The doctor report carries it
        assert!(rootful.checks.iter().any(|c| c.name == "image-builds"));
        assert!(doctor_with(vec![]).await.build_check().is_none());
    }

    #[tokio::test]
    async fn apparmor_warning_needs_docker_restriction_and_no_profile() {
        let docker = doctor_with(vec![Mock::ok(RuntimeKind::Docker, "27.1.1", true)]).await;
        let warns = async |report: &DoctorReport, restricted, profile| {
            report
                .apparmor_check(restricted, profile, "img")
                .await
                .is_some_and(|check| check.status == CheckStatus::Warn)
        };
        assert!(warns(&docker, Some(true), None).await);
        assert!(!warns(&docker, Some(true), Some("macworp-snakemake")).await);
        assert!(!warns(&docker, Some(false), None).await);
        assert!(!warns(&docker, None, None).await);
        // Docker stays a Snakemake runtime next to Podman: a run may choose it
        let both = doctor_with(vec![
            Mock::ok(RuntimeKind::Podman, "5.2.1", true),
            Mock::ok(RuntimeKind::Docker, "27.1.1", true),
        ])
        .await;
        assert!(warns(&both, Some(true), None).await);
    }

    /// The progress receiver check follows the probe container: connected, image missing,
    /// connection refused or dropped.
    #[tokio::test]
    async fn progress_check_reports_unreachable_receiver() {
        let check = async |probe: Result<(), &str>| {
            let report = doctor_with(vec![Arc::new(Mock {
                kind: RuntimeKind::Podman,
                result: Ok(RuntimeInfo {
                    kind: RuntimeKind::Podman,
                    version: "5.2.1".to_string(),
                    rootless: Some(true),
                    storage_root: None,
                    socket: None,
                    socket_exists: None,
                    unsupported_socket: None,
                    memory_bytes: None,
                }),
                probe: probe.map_err(String::from),
            })])
            .await;
            report.progress_check("img").await.remove(0)
        };
        assert_eq!(check(Ok(())).await.status, CheckStatus::Ok);
        for stderr in [
            "Unable to find image 'img' locally",
            "Error: img: image not known",
        ] {
            let missing = check(Err(stderr)).await;
            assert_eq!(missing.status, CheckStatus::Ok);
            assert!(missing.message.contains("not verified"));
        }
        let blocked = check(Err("timed out")).await;
        assert_eq!(blocked.status, CheckStatus::Warn);
        assert!(blocked.message.contains("firewall"));
        // wslc runs no engines that report progress
        let wslc = doctor_with(vec![Mock::ok(RuntimeKind::Wslc, "1", true)]).await;
        assert!(wslc.progress_check("img").await.is_empty());
    }

    /// A configured profile is probed with a container: loaded, not loaded, image missing.
    #[tokio::test]
    async fn apparmor_probe_reports_unloaded_profiles() {
        let probe = async |result: Result<(), &str>| {
            let docker = Arc::new(Mock {
                kind: RuntimeKind::Docker,
                result: Ok(RuntimeInfo {
                    kind: RuntimeKind::Docker,
                    version: "27.1.1".into(),
                    rootless: Some(true),
                    storage_root: None,
                    socket: None,
                    socket_exists: None,
                    unsupported_socket: None,
                    memory_bytes: None,
                }),
                probe: result.map_err(String::from),
            });
            DoctorReport::apparmor_probe(&*docker, "macworp-snakemake", "img").await
        };
        assert_eq!(probe(Ok(())).await.status, CheckStatus::Ok);
        let unloaded = probe(Err("apparmor profile not found")).await;
        assert_eq!(unloaded.status, CheckStatus::Warn);
        assert!(unloaded.message.contains("apparmor_parser"));
        let no_image = probe(Err("Unable to find image 'img' locally")).await;
        assert_eq!(no_image.status, CheckStatus::Ok);
        assert!(no_image.message.contains("not verified"));
    }

    #[tokio::test]
    async fn old_version_fails() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Podman, "3.4.4", true)]).await;
        assert!(!report.is_ok());
        assert!(report.into_runtimes().is_err());
    }

    #[tokio::test]
    async fn falls_back_to_second_candidate() {
        let report = doctor_with(vec![
            Mock::down(RuntimeKind::Podman),
            Mock::ok(RuntimeKind::Docker, "27.1.1", true),
        ])
        .await;
        assert!(report.is_ok());
        assert_eq!(report.runtimes.len(), 1);
        assert_eq!(report.runtimes[0].info.kind, RuntimeKind::Docker);
        assert_eq!(report.checks[0].status, CheckStatus::Warn);
        assert!(report.unavailable_engines().is_empty());
    }

    #[tokio::test]
    async fn podman_and_docker_together_run_every_engine() {
        let report = doctor_with(vec![
            Mock::ok(RuntimeKind::Podman, "5.2.1", true),
            Mock::ok(RuntimeKind::Docker, "27.1.1", true),
        ])
        .await;
        assert!(report.is_ok());
        assert!(report.unavailable_engines().is_empty());
        assert_eq!(
            report.runtime_for(&Engine::Nextflow).unwrap().info.kind,
            RuntimeKind::Podman
        );
        assert_eq!(
            report.runtime_for(&Engine::Snakemake).unwrap().info.kind,
            // the first runtime supporting the engine wins, Podman does on Linux hosts
            if RuntimeKind::podman_runs_snakemake() {
                RuntimeKind::Podman
            } else {
                RuntimeKind::Docker
            }
        );
        assert!(report.checks.iter().all(|c| c.name != "engines"));
        assert_eq!(report.into_runtimes().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn too_old_candidate_only_warns_next_to_a_working_one() {
        let report = doctor_with(vec![
            Mock::ok(RuntimeKind::Podman, "3.4.4", true),
            Mock::ok(RuntimeKind::Docker, "27.1.1", true),
        ])
        .await;
        assert!(report.is_ok());
        assert_eq!(report.runtimes.len(), 1);
        assert!(report.checks.iter().all(|c| c.status != CheckStatus::Fail));
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "version" && c.status == CheckStatus::Warn)
        );
    }

    #[tokio::test]
    async fn nothing_usable_fails_with_hints() {
        let report = doctor_with(vec![
            Mock::down(RuntimeKind::Podman),
            Mock::down(RuntimeKind::Docker),
        ])
        .await;
        assert!(!report.is_ok());
        let text = report.to_string();
        assert!(text.contains("podman machine start"));
        assert!(text.contains("docker daemon"));
        assert!(report.into_runtimes().is_err());
    }

    #[tokio::test]
    async fn wslc_only_limits_engines() {
        let report = doctor_with(vec![Mock::ok(RuntimeKind::Wslc, "2.9.4.0", false)]).await;
        // wslc reports no rootless state in reality, the mock only needs a usable runtime
        assert!(report.is_ok());
        assert_eq!(
            report.unavailable_engines(),
            vec![Engine::Nextflow, Engine::Snakemake, Engine::Cwl]
        );
        assert!(
            report
                .to_string()
                .contains("cannot run Nextflow, Snakemake, CWL")
        );
    }

    #[tokio::test]
    async fn podman_only_loses_snakemake_and_wslc_loses_to_it() {
        let report = doctor_with(vec![
            Mock::ok(RuntimeKind::Podman, "5.2.1", true),
            Mock::ok(RuntimeKind::Wslc, "2.9.4.0", true),
        ])
        .await;
        let expected = if RuntimeKind::podman_runs_snakemake() {
            vec![]
        } else {
            vec![Engine::Snakemake]
        };
        assert_eq!(report.unavailable_engines(), expected);
    }

    #[tokio::test]
    async fn podman_runs_snakemake_on_linux_hosts_only_docker_everywhere() {
        let podman = doctor_with(vec![Mock::ok(RuntimeKind::Podman, "5.2.1", true)]).await;
        if RuntimeKind::podman_runs_snakemake() {
            assert!(podman.unavailable_engines().is_empty());
        } else {
            assert_eq!(podman.unavailable_engines(), vec![Engine::Snakemake]);
            assert!(podman.to_string().contains("cannot run Snakemake"));
        }

        let docker = doctor_with(vec![Mock::ok(RuntimeKind::Docker, "27.0.1", true)]).await;
        assert!(docker.unavailable_engines().is_empty());
    }

    #[tokio::test]
    async fn no_runtime_makes_all_engines_unavailable() {
        assert_eq!(doctor_with(vec![]).await.unavailable_engines().len(), 4);
    }

    #[tokio::test]
    async fn no_candidates_fails() {
        assert!(!doctor_with(vec![]).await.is_ok());
    }

    /// Runtime info for the socket check tests.
    ///
    /// # Arguments
    /// * `kind` - Runtime kind
    /// * `socket_exists` - What the runtime says about its socket file
    /// * `unsupported_socket` - Non-Unix socket address, if any
    fn socket_info(
        kind: RuntimeKind,
        socket_exists: Option<bool>,
        unsupported_socket: Option<&str>,
    ) -> RuntimeInfo {
        RuntimeInfo {
            kind,
            version: "5.7.0".into(),
            rootless: Some(true),
            storage_root: None,
            socket: Some(PathBuf::from("/run/user/1000/podman/podman.sock")),
            socket_exists,
            unsupported_socket: unsupported_socket.map(String::from),
            memory_bytes: None,
        }
    }

    /// Memory warnings: only VM-based hosts, only below the minimum, with the setting that fixes it.
    #[test]
    fn memory_check_warns_for_small_vms_only() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let info = |kind, gib: u64| RuntimeInfo {
            memory_bytes: Some(gib * GIB),
            ..socket_info(kind, None, None)
        };
        let small = memory_check(&info(RuntimeKind::Podman, 2), true, false).unwrap();
        assert_eq!(small.status, CheckStatus::Warn);
        assert!(small.message.contains("podman machine set --memory"));
        let docker = memory_check(&info(RuntimeKind::Docker, 2), true, false).unwrap();
        assert!(docker.message.contains("Docker Desktop"));
        let windows = memory_check(&info(RuntimeKind::Podman, 2), true, true).unwrap();
        assert!(windows.message.contains(".wslconfig"));
        assert_eq!(
            memory_check(&info(RuntimeKind::Podman, 8), true, false)
                .unwrap()
                .status,
            CheckStatus::Ok
        );
        // Linux uses the host's memory, unknown memory is not judged
        assert!(memory_check(&info(RuntimeKind::Podman, 2), false, false).is_none());
        assert!(memory_check(&socket_info(RuntimeKind::Podman, None, None), true, false).is_none());
    }

    #[test]
    fn missing_podman_socket_warns_with_the_unit_to_start() {
        let check = socket_check(&socket_info(RuntimeKind::Podman, Some(false), None)).unwrap();
        assert_eq!(check.status, CheckStatus::Warn);
        assert!(check.message.contains("podman.socket"), "{}", check.message);
    }

    #[test]
    fn named_pipe_warns_that_only_container_workflows_run() {
        let check = socket_check(&socket_info(
            RuntimeKind::Docker,
            None,
            Some("npipe:////./pipe/docker_engine"),
        ))
        .unwrap();
        assert_eq!(check.status, CheckStatus::Warn);
        assert!(check.message.contains("npipe:"), "{}", check.message);
    }

    #[test]
    fn existing_or_unreported_socket_is_ok_and_wslc_has_no_check() {
        for exists in [Some(true), None] {
            let check = socket_check(&socket_info(RuntimeKind::Podman, exists, None)).unwrap();
            assert_eq!(check.status, CheckStatus::Ok);
        }
        assert!(socket_check(&socket_info(RuntimeKind::Wslc, None, None)).is_none());
    }

    /// The shared-folders check names the folders the VM does not see, with the fix.
    #[test]
    fn shared_folders_check_names_missing_folders() {
        let shared =
            SharedFolders::from_docker_desktop(r#"{"FilesharingDirectories":["/shared"]}"#)
                .unwrap();
        let folder = |label: &str, path: &str| (label.to_string(), std::path::PathBuf::from(path));
        let ok = DoctorReport::shared_folders_check(&shared, &[folder("projects", "/shared/p")]);
        assert_eq!(ok.status, CheckStatus::Ok);
        let warn = DoctorReport::shared_folders_check(
            &shared,
            &[
                folder("projects", "/shared/p"),
                folder("reference data", "/opt/ref"),
            ],
        );
        assert_eq!(warn.status, CheckStatus::Warn);
        assert!(warn.message.contains("reference data (`/opt/ref`)"));
        assert!(!warn.message.contains("projects"));
        assert!(warn.message.contains("File sharing"));
    }
}
