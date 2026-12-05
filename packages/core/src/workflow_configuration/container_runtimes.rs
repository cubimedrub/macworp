use std::fmt;

use serde::{Deserialize, Serialize};
use strum::{EnumIter, IntoEnumIterator};

use super::engine::Engine;

/// Container runtimes a workflow can be restricted to, see
/// [`super::WorkflowConfiguration::container_runtimes`]. The names are machine-independent, so
/// they are part of exported workflows.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, EnumIter,
)]
#[serde(rename_all = "lowercase")]
pub enum ContainerRuntimeName {
    /// Podman (rootless preferred)
    Podman,
    /// Docker
    Docker,
    /// WSL Containers (`wslc.exe`, Windows only)
    Wslc,
}

/// How well a runtime runs an engine, for the editor and for validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// The runtime runs the engine on every host
    Supported,
    /// It depends on the host (Podman runs Snakemake on Linux without SELinux enforcing only)
    HostDependent,
    /// The runtime cannot run the engine anywhere
    Unsupported,
}

impl ContainerRuntimeName {
    /// The runtime with this program name (`podman`, `docker`, `wslc`), `None` for others.
    ///
    /// # Arguments
    /// * `name` - program name as listed in `RuntimeEntry::name`
    pub fn from_name(name: &str) -> Option<Self> {
        Self::iter().find(|runtime| runtime.as_str() == name)
    }

    /// Name as used on the command line and in logs (`podman`, `docker`, `wslc`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Podman => "podman",
            Self::Docker => "docker",
            Self::Wslc => "wslc",
        }
    }

    /// Whether this runtime can run workflows of `engine` on any host. This is an upper bound
    /// that does not depend on the machine: Docker runs everything; Podman runs Snakemake only
    /// on some Linux hosts (so it counts as possible here, the worker decides per host, see
    /// `docs/container-runtimes.md`); `wslc` has no sibling-container access and only runs
    /// plain `Container` workflows.
    ///
    /// # Arguments
    /// * `engine` - the engine of the workflow
    pub fn possible_for(self, engine: &Engine) -> bool {
        self.support_for(engine) != Support::Unsupported
    }

    /// How well this runtime runs `engine`, independent of the machine (see
    /// [`Self::possible_for`] for the reasons).
    ///
    /// # Arguments
    /// * `engine` - the engine of the workflow
    pub fn support_for(self, engine: &Engine) -> Support {
        match (self, engine) {
            (Self::Wslc, Engine::Container) => Support::Supported,
            (Self::Wslc, _) => Support::Unsupported,
            (Self::Podman, Engine::Snakemake) => Support::HostDependent,
            (Self::Docker | Self::Podman, _) => Support::Supported,
        }
    }
}

impl fmt::Display for ContainerRuntimeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The runtimes a worker can run one engine on, as it advertises them. A worker only offers
/// runtimes that are usable, support the engine and are not excluded by its own setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineRuntimes {
    /// The engine
    pub engine: Engine,
    /// Runtimes the worker can start this engine on
    pub runtimes: Vec<ContainerRuntimeName>,
}

impl EngineRuntimes {
    /// Capabilities of a worker that names engines only (older workers, tests): every runtime
    /// counts as available for them, so only the engine filters.
    ///
    /// # Arguments
    /// * `engines` - the engines the worker offers
    pub fn any_runtime(engines: &[Engine]) -> Vec<Self> {
        engines
            .iter()
            .map(|engine| Self {
                engine: engine.clone(),
                runtimes: ContainerRuntimeName::iter().collect(),
            })
            .collect()
    }

    /// Whether a worker with these `capabilities` can run a workflow: it offers the engine on at
    /// least one runtime the workflow allows.
    ///
    /// # Arguments
    /// * `capabilities` - what the worker advertises
    /// * `engine` - engine of the workflow
    /// * `allowed` - the workflow's `container_runtimes`, empty for "any the engine supports"
    pub fn can_serve(
        capabilities: &[Self],
        engine: &Engine,
        allowed: &[ContainerRuntimeName],
    ) -> bool {
        capabilities
            .iter()
            .filter(|offer| offer.engine == *engine)
            .any(|offer| {
                offer
                    .runtimes
                    .iter()
                    .any(|runtime| allowed.is_empty() || allowed.contains(runtime))
            })
    }
}

/// Checks a workflow's runtime list: no duplicates and at least one runtime that can run the
/// engine on some host. An empty list means "everything the engine supports" and is valid.
///
/// # Arguments
/// * `runtimes` - the list as stored in the configuration
/// * `engine` - the engine of the workflow
pub fn validate(runtimes: &[ContainerRuntimeName], engine: &Engine) -> Result<(), String> {
    for (index, runtime) in runtimes.iter().enumerate() {
        if runtimes[..index].contains(runtime) {
            return Err(format!("Container runtime `{runtime}` is listed twice"));
        }
    }
    if !runtimes.is_empty() && !runtimes.iter().any(|runtime| runtime.possible_for(engine)) {
        let names: Vec<_> = runtimes.iter().map(|runtime| runtime.as_str()).collect();
        return Err(format!(
            "The {engine:?} engine cannot run on {}, choose Docker or Podman",
            names.join(", ")
        ));
    }
    Ok(())
}

#[cfg(test)]
/// Tests of the runtime list rules.
mod tests {
    use super::*;

    /// Lowercase names in JSON, like the command line.
    #[test]
    fn names_are_lowercase_in_json() {
        let json =
            serde_json::to_string(&[ContainerRuntimeName::Podman, ContainerRuntimeName::Wslc])
                .unwrap();
        assert_eq!(json, r#"["podman","wslc"]"#);
        assert!(serde_json::from_str::<ContainerRuntimeName>(r#""Docker""#).is_err());
    }

    /// Empty list is valid for every engine; duplicates are refused.
    #[test]
    fn empty_ok_duplicates_refused() {
        assert_eq!(validate(&[], &Engine::Snakemake), Ok(()));
        let twice = [ContainerRuntimeName::Docker, ContainerRuntimeName::Docker];
        assert!(
            validate(&twice, &Engine::Nextflow)
                .unwrap_err()
                .contains("twice")
        );
    }

    /// `wslc` alone only runs `Container`; with Docker next to it the engine is fine.
    #[test]
    fn wslc_only_runs_container() {
        let wslc = [ContainerRuntimeName::Wslc];
        assert_eq!(validate(&wslc, &Engine::Container), Ok(()));
        for engine in [Engine::Nextflow, Engine::Snakemake, Engine::Cwl] {
            assert!(validate(&wslc, &engine).is_err());
        }
        let both = [ContainerRuntimeName::Wslc, ContainerRuntimeName::Docker];
        assert_eq!(validate(&both, &Engine::Cwl), Ok(()));
    }

    /// Support per runtime and engine, as shown in the editor.
    #[test]
    fn support_levels() {
        assert_eq!(
            ContainerRuntimeName::Docker.support_for(&Engine::Snakemake),
            Support::Supported
        );
        assert_eq!(
            ContainerRuntimeName::Podman.support_for(&Engine::Snakemake),
            Support::HostDependent
        );
        assert_eq!(
            ContainerRuntimeName::Podman.support_for(&Engine::Cwl),
            Support::Supported
        );
        assert_eq!(
            ContainerRuntimeName::Wslc.support_for(&Engine::Nextflow),
            Support::Unsupported
        );
        assert_eq!(
            ContainerRuntimeName::Wslc.support_for(&Engine::Container),
            Support::Supported
        );
    }

    /// A worker serves a run when one runtime it offers for the engine is allowed.
    #[test]
    fn capabilities_match_engine_and_runtime() {
        let podman_only = vec![EngineRuntimes {
            engine: Engine::Nextflow,
            runtimes: vec![ContainerRuntimeName::Podman],
        }];
        let serves = |engine: &Engine, allowed: &[ContainerRuntimeName]| {
            EngineRuntimes::can_serve(&podman_only, engine, allowed)
        };
        assert!(serves(&Engine::Nextflow, &[]));
        assert!(serves(&Engine::Nextflow, &[ContainerRuntimeName::Podman]));
        assert!(!serves(&Engine::Nextflow, &[ContainerRuntimeName::Docker]));
        assert!(!serves(&Engine::Snakemake, &[]));
        let any = EngineRuntimes::any_runtime(&[Engine::Cwl]);
        assert!(EngineRuntimes::can_serve(
            &any,
            &Engine::Cwl,
            &[ContainerRuntimeName::Docker]
        ));
    }

    /// Podman for Snakemake is allowed (the host decides at run time).
    #[test]
    fn podman_snakemake_is_host_dependent_not_refused() {
        assert_eq!(
            validate(&[ContainerRuntimeName::Podman], &Engine::Snakemake),
            Ok(())
        );
    }
}
