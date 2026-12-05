use std::fmt;

use serde::{Deserialize, Serialize};
use strum::EnumIter;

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

impl ContainerRuntimeName {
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
        match self {
            Self::Docker | Self::Podman => true,
            Self::Wslc => matches!(engine, Engine::Container),
        }
    }
}

impl fmt::Display for ContainerRuntimeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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

    /// Podman for Snakemake is allowed (the host decides at run time).
    #[test]
    fn podman_snakemake_is_host_dependent_not_refused() {
        assert_eq!(
            validate(&[ContainerRuntimeName::Podman], &Engine::Snakemake),
            Ok(())
        );
    }
}
