use std::fmt;

use macworp_core::{
    runtime_status::{RuntimeProbe, RuntimeState},
    workflow_configuration::{container_runtimes::ContainerRuntimeName, engine::Engine},
};

use super::{Candidate, CandidateState, RuntimeKind};

impl From<ContainerRuntimeName> for RuntimeKind {
    fn from(name: ContainerRuntimeName) -> Self {
        match name {
            ContainerRuntimeName::Podman => Self::Podman,
            ContainerRuntimeName::Docker => Self::Docker,
            ContainerRuntimeName::Wslc => Self::Wslc,
        }
    }
}

impl From<RuntimeKind> for ContainerRuntimeName {
    fn from(kind: RuntimeKind) -> Self {
        match kind {
            RuntimeKind::Podman => Self::Podman,
            RuntimeKind::Docker => Self::Docker,
            RuntimeKind::Wslc => Self::Wslc,
        }
    }
}

/// Why a runtime candidate was not chosen for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// The program is not installed on the worker
    NotInstalled,
    /// Installed but not answering (stopped machine or daemon, failed check); never started for
    /// a run
    Stopped,
    /// The runtime cannot run the engine (see `RuntimeKind::supports_engine`)
    EngineUnsupported,
    /// The workflow's `container_runtimes` list does not name it
    ExcludedByWorkflow,
    /// Another runtime is forced through `--container-runtime` / `MACWORP_CONTAINER_RUNTIME`
    NotForced,
    /// Usable and allowed, but an earlier runtime in the preference order was chosen
    Outranked,
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotInstalled => "not installed",
            Self::Stopped => "stopped",
            Self::EngineUnsupported => "engine unsupported",
            Self::ExcludedByWorkflow => "excluded by the workflow",
            Self::NotForced => "another runtime is forced",
            Self::Outranked => "a preferred runtime was chosen",
        })
    }
}

/// The runtime picked for a run and why the others were not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The runtime the run uses
    pub chosen: RuntimeKind,
    /// Whether it is the only candidate because of a forced setting
    pub forced: bool,
    /// Every other candidate in preference order, with the reason
    pub skipped: Vec<(RuntimeKind, SkipReason)>,
}

impl Choice {
    /// One line for the run log: the runtime, how it was decided and the skipped candidates.
    pub fn log_line(&self) -> String {
        let why = if self.forced {
            "forced by the worker setting"
        } else {
            "first usable runtime in the order podman, docker, wslc that the engine and the workflow allow"
        };
        let mut line = format!("Container runtime: {} ({why})", self.chosen);
        if !self.skipped.is_empty() {
            let skipped: Vec<_> = self
                .skipped
                .iter()
                .map(|(kind, reason)| format!("{kind}: {reason}"))
                .collect();
            line.push_str(&format!("; skipped {}", skipped.join(", ")));
        }
        line
    }
}

/// No runtime on the worker can serve a run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Refusal {
    /// Names the missing runtime, e.g. "this workflow needs Docker; the worker has only Podman"
    pub message: String,
    /// Every candidate with the reason it was rejected
    pub skipped: Vec<(RuntimeKind, SkipReason)>,
}

/// The usable runtimes of a worker together with the rule that picks one per run, as the
/// doctor found them. Handed to the worker as one unit so the selection knows the candidates
/// that were stopped or missing.
#[derive(Debug, Clone)]
pub struct RuntimeSet {
    /// Usable runtimes in preference order
    pub runtimes: Vec<std::sync::Arc<dyn super::ContainerRuntime>>,
    /// The per-run choice over every probed candidate
    pub selection: RuntimeSelection,
}

impl RuntimeSet {
    /// The runtime kinds in order, to tell whether two sets differ.
    pub fn kinds(&self) -> Vec<RuntimeKind> {
        self.runtimes.iter().map(|runtime| runtime.kind()).collect()
    }
}

/// The container runtimes of one worker and the rule that picks one per run.
#[derive(Debug, Clone)]
pub struct RuntimeSelection {
    /// Candidates in preference order with their state
    candidates: Vec<Candidate>,
    /// A runtime that must be used, if set
    forced: Option<RuntimeKind>,
}

impl RuntimeSelection {
    /// # Arguments
    /// * `candidates` - every runtime the doctor probed, in preference order (podman before
    ///   docker before wslc)
    /// * `forced` - the only runtime allowed (`--container-runtime`), `None` for no force
    pub fn new(candidates: Vec<Candidate>, forced: Option<RuntimeKind>) -> Self {
        Self { candidates, forced }
    }

    /// A selection over runtimes already known to be usable, for callers that no longer have
    /// the doctor report (the desktop restarts its worker with the usable list). Candidates
    /// that were stopped or missing are not known then and do not appear in skip reasons.
    ///
    /// # Arguments
    /// * `runtimes` - usable runtimes in preference order
    /// * `forced` - the only runtime allowed, `None` for no force
    pub fn from_usable(
        runtimes: &[std::sync::Arc<dyn super::ContainerRuntime>],
        forced: Option<RuntimeKind>,
    ) -> Self {
        let candidates = runtimes
            .iter()
            .map(|runtime| Candidate {
                kind: runtime.kind(),
                state: CandidateState::Usable {
                    version: String::new(),
                },
            })
            .collect();
        Self::new(candidates, forced)
    }

    /// What was found out about every candidate, for the worker's announcement: usable,
    /// installed but not answering (a worker cannot start engines, so never "stopped"), or not
    /// installed.
    pub fn probes(&self) -> Vec<RuntimeProbe> {
        self.candidates
            .iter()
            .map(|candidate| RuntimeProbe {
                runtime: candidate.kind.into(),
                state: match candidate.state {
                    CandidateState::Usable { .. } => RuntimeState::Usable,
                    CandidateState::NotInstalled { .. } => RuntimeState::NotInstalled,
                    CandidateState::Unreachable { .. } => RuntimeState::Unreachable,
                },
            })
            .collect()
    }

    /// Runtimes that answer, in preference order.
    pub fn usable(&self) -> Vec<RuntimeKind> {
        self.candidates
            .iter()
            .filter(|candidate| matches!(candidate.state, CandidateState::Usable { .. }))
            .map(|candidate| candidate.kind)
            .collect()
    }

    /// Picks the runtime for a run: among the candidates that are usable, run the engine and
    /// are named by the workflow (any if its list is empty), the first in preference order. A
    /// forced runtime is the only candidate.
    ///
    /// # Arguments
    /// * `engine` - engine of the workflow
    /// * `allowed` - the workflow's `container_runtimes`, empty for "all the engine supports"
    ///
    /// Returns a [`Refusal`] naming the missing runtime if none qualifies.
    pub fn choose(
        &self,
        engine: &Engine,
        allowed: &[ContainerRuntimeName],
    ) -> Result<Choice, Refusal> {
        let verdicts: Vec<(RuntimeKind, Option<SkipReason>)> = self
            .candidates
            .iter()
            .map(|candidate| {
                let kind = candidate.kind;
                let reason = if self.forced.is_some_and(|forced| forced != kind) {
                    Some(SkipReason::NotForced)
                } else {
                    match &candidate.state {
                        CandidateState::NotInstalled { .. } => Some(SkipReason::NotInstalled),
                        CandidateState::Unreachable { .. } => Some(SkipReason::Stopped),
                        CandidateState::Usable { .. } if !kind.supports_engine(engine) => {
                            Some(SkipReason::EngineUnsupported)
                        }
                        CandidateState::Usable { .. }
                            if !allowed.is_empty() && !allowed.contains(&kind.into()) =>
                        {
                            Some(SkipReason::ExcludedByWorkflow)
                        }
                        CandidateState::Usable { .. } => None,
                    }
                };
                (kind, reason)
            })
            .collect();

        let Some(chosen) = verdicts
            .iter()
            .find_map(|(kind, reason)| reason.is_none().then_some(*kind))
        else {
            let skipped: Vec<_> = verdicts
                .into_iter()
                .filter_map(|(kind, reason)| reason.map(|reason| (kind, reason)))
                .collect();
            return Err(Refusal {
                message: self.refusal_message(engine, allowed, &skipped),
                skipped,
            });
        };
        let skipped = verdicts
            .into_iter()
            .filter(|(kind, _)| *kind != chosen)
            .map(|(kind, reason)| (kind, reason.unwrap_or(SkipReason::Outranked)))
            .collect();
        Ok(Choice {
            chosen,
            forced: self.forced.is_some(),
            skipped,
        })
    }

    /// Text for a refused run. Prefers naming what the workflow needs ("needs Docker; the
    /// worker has only Podman") over a generic list.
    fn refusal_message(
        &self,
        engine: &Engine,
        allowed: &[ContainerRuntimeName],
        skipped: &[(RuntimeKind, SkipReason)],
    ) -> String {
        let usable: Vec<String> = self.usable().iter().map(|kind| kind.to_string()).collect();
        let has = if usable.is_empty() {
            "the worker has no usable container runtime".to_string()
        } else {
            format!("the worker has only {}", usable.join(" and "))
        };
        let needs = if allowed.is_empty() {
            format!("the {engine:?} engine needs a runtime that supports it")
        } else {
            let names: Vec<_> = allowed.iter().map(|name| name.to_string()).collect();
            format!("this workflow needs {}", names.join(" or "))
        };
        let detail: Vec<_> = skipped
            .iter()
            .map(|(kind, reason)| format!("{kind}: {reason}"))
            .collect();
        format!("{needs}; {has} ({})", detail.join(", "))
    }
}

#[cfg(test)]
/// Tests of the per-run runtime choice.
mod tests {
    use super::*;

    /// A usable candidate.
    fn usable(kind: RuntimeKind) -> Candidate {
        Candidate {
            kind,
            state: CandidateState::Usable {
                version: "1".into(),
            },
        }
    }

    /// A candidate that is installed but stopped.
    fn stopped(kind: RuntimeKind) -> Candidate {
        Candidate {
            kind,
            state: CandidateState::Unreachable {
                reason: "no daemon".into(),
            },
        }
    }

    /// A candidate that is not installed.
    fn missing(kind: RuntimeKind) -> Candidate {
        Candidate {
            kind,
            state: CandidateState::NotInstalled {
                binary: kind.binary_name().into(),
                searched: None,
            },
        }
    }

    /// The announcement carries one probe per candidate, a runtime that does not answer is
    /// "unreachable" and one that is absent "not installed".
    #[test]
    fn probes_describe_every_candidate() {
        let selection = RuntimeSelection::new(
            vec![
                stopped(RuntimeKind::Podman),
                usable(RuntimeKind::Docker),
                missing(RuntimeKind::Wslc),
            ],
            None,
        );
        assert_eq!(
            selection.probes(),
            [
                RuntimeProbe {
                    runtime: ContainerRuntimeName::Podman,
                    state: RuntimeState::Unreachable
                },
                RuntimeProbe {
                    runtime: ContainerRuntimeName::Docker,
                    state: RuntimeState::Usable
                },
                RuntimeProbe {
                    runtime: ContainerRuntimeName::Wslc,
                    state: RuntimeState::NotInstalled
                },
            ]
        );
    }

    /// Podman and Docker in the default order.
    fn both() -> RuntimeSelection {
        RuntimeSelection::new(
            vec![usable(RuntimeKind::Podman), usable(RuntimeKind::Docker)],
            None,
        )
    }

    /// No list, no force: Podman wins whenever it can run the engine.
    #[test]
    fn podman_preferred_when_nothing_is_given() {
        let choice = both().choose(&Engine::Nextflow, &[]).unwrap();
        assert_eq!(choice.chosen, RuntimeKind::Podman);
        assert_eq!(
            choice.skipped,
            vec![(RuntimeKind::Docker, SkipReason::Outranked)]
        );
    }

    /// A workflow list moves the run to Docker and excludes Podman.
    #[test]
    fn workflow_list_selects_docker() {
        let choice = both()
            .choose(&Engine::Nextflow, &[ContainerRuntimeName::Docker])
            .unwrap();
        assert_eq!(choice.chosen, RuntimeKind::Docker);
        assert_eq!(
            choice.skipped,
            vec![(RuntimeKind::Podman, SkipReason::ExcludedByWorkflow)]
        );
    }

    /// An engine Podman cannot run lands on Docker even without a list.
    #[test]
    fn unsupported_engine_falls_to_docker() {
        if RuntimeKind::Podman.supports_engine(&Engine::Snakemake) {
            return; // Linux host without SELinux: Podman runs Snakemake here
        }
        let choice = both().choose(&Engine::Snakemake, &[]).unwrap();
        assert_eq!(choice.chosen, RuntimeKind::Docker);
        assert_eq!(
            choice.skipped,
            vec![(RuntimeKind::Podman, SkipReason::EngineUnsupported)]
        );
    }

    /// A stopped runtime is skipped with reason `stopped`, an absent one with `not installed`.
    #[test]
    fn stopped_and_missing_are_skipped_and_logged() {
        let selection = RuntimeSelection::new(
            vec![
                stopped(RuntimeKind::Podman),
                usable(RuntimeKind::Docker),
                missing(RuntimeKind::Wslc),
            ],
            None,
        );
        let choice = selection.choose(&Engine::Nextflow, &[]).unwrap();
        assert_eq!(choice.chosen, RuntimeKind::Docker);
        assert_eq!(
            choice.skipped,
            vec![
                (RuntimeKind::Podman, SkipReason::Stopped),
                (RuntimeKind::Wslc, SkipReason::NotInstalled),
            ]
        );
        let line = choice.log_line();
        assert!(line.starts_with("Container runtime: docker"));
        assert!(line.contains("podman: stopped") && line.contains("wslc: not installed"));
    }

    /// A forced runtime is the only candidate; a workflow that cannot use it is refused.
    #[test]
    fn force_is_hard() {
        let forced = RuntimeSelection::new(
            vec![usable(RuntimeKind::Podman), usable(RuntimeKind::Docker)],
            Some(RuntimeKind::Podman),
        );
        let choice = forced.choose(&Engine::Nextflow, &[]).unwrap();
        assert!(choice.forced);
        assert_eq!(choice.chosen, RuntimeKind::Podman);
        let refusal = forced
            .choose(&Engine::Nextflow, &[ContainerRuntimeName::Docker])
            .unwrap_err();
        assert!(refusal.message.contains("needs docker"), "{refusal}");
        assert!(
            refusal.message.contains("only podman and docker"),
            "{refusal}"
        );
    }

    /// Refusal names the needed runtime and what the worker has.
    #[test]
    fn refusal_names_the_missing_runtime() {
        let podman_only = RuntimeSelection::new(vec![usable(RuntimeKind::Podman)], None);
        let refusal = podman_only
            .choose(&Engine::Cwl, &[ContainerRuntimeName::Docker])
            .unwrap_err();
        assert_eq!(
            refusal.message,
            "this workflow needs docker; the worker has only podman (podman: excluded by the workflow)"
        );
    }

    /// With no runtime at all the engine alone is the problem.
    #[test]
    fn nothing_usable_is_refused() {
        let none = RuntimeSelection::new(vec![missing(RuntimeKind::Podman)], None);
        let refusal = none.choose(&Engine::Container, &[]).unwrap_err();
        assert!(refusal.message.contains("no usable container runtime"));
    }
}
