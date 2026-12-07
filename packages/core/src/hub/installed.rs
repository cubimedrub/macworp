//! Whether a hub entry is already among the user's own workflows.

use crate::{
    hub::{HubIndexEntry, HubSourceKind},
    responses::WorkflowIntegrationResponse,
    workflow_configuration::source::Source,
};

/// How a catalog entry relates to the user's own workflows. An installed copy has no link to the
/// hub, so it is recognised by what it runs: same engine, same repository or pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstalledState {
    /// No workflow of the user runs this entry's source
    NotInstalled,
    /// A workflow of the user runs this source at the version the hub lists
    Installed {
        /// Id of that workflow
        workflow_id: i64,
    },
    /// A workflow of the user runs this source, but at another version than the hub lists
    /// (older or newer, versions are not ordered here)
    DifferentVersion {
        /// Id of that workflow
        workflow_id: i64,
        /// Version the workflow is pinned to, `None` if it follows the default
        installed: Option<String>,
    },
}

impl InstalledState {
    /// Looks for the entry among the workflows. A workflow at the listed version wins over one
    /// at another version; otherwise the first match in list order is reported.
    ///
    /// # Arguments
    /// * `entry` - a line of the hub index
    /// * `workflows` - the user's own workflows
    pub fn of(entry: &HubIndexEntry, workflows: &[WorkflowIntegrationResponse]) -> Self {
        let mut different = None;
        for workflow in workflows {
            let configuration = workflow.configuration();
            if *configuration.engine() != entry.engine {
                continue;
            }
            let Some((kind, name)) = HubSourceKind::identify(configuration.source()) else {
                continue;
            };
            if kind != entry.source_kind || name != entry.source {
                continue;
            }
            let version = match configuration.source() {
                Source::Remote(remote) => remote.version(),
                Source::NfCore(nf_core) => nf_core.version(),
                Source::Local(_) | Source::Image(_) => None,
            };
            if version.map(String::as_str) == Some(entry.version.as_str()) {
                return Self::Installed {
                    workflow_id: workflow.id,
                };
            }
            different.get_or_insert(Self::DifferentVersion {
                workflow_id: workflow.id,
                installed: version.cloned(),
            });
        }
        different.unwrap_or(Self::NotInstalled)
    }
}

#[cfg(test)]
/// Tests of the matching.
mod tests {
    use super::*;
    use crate::workflow_configuration::{
        WorkflowConfiguration,
        engine::Engine,
        source::{LocalSource, NfCoreSource, RemoteSource},
    };

    /// A catalog line for a remote workflow at `v2.0.0`.
    fn entry() -> HubIndexEntry {
        HubIndexEntry {
            id: "tool".into(),
            title: "Tool".into(),
            summary: "Does things".into(),
            tags: vec![],
            license: "MIT".into(),
            engine: Engine::Nextflow,
            source_kind: HubSourceKind::Remote,
            source: "https://github.com/lab/tool".into(),
            version: "v2.0.0".into(),
            contact_email: "a@uni-bochum.de".into(),
            sha256: "a".repeat(64),
        }
    }

    /// A workflow of the user.
    ///
    /// # Arguments
    /// * `id` - id of the workflow
    /// * `engine` - its engine
    /// * `source` - its source
    fn workflow(id: i64, engine: Engine, source: Source) -> WorkflowIntegrationResponse {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.engine_mut() = engine;
        *configuration.source_mut() = source;
        WorkflowIntegrationResponse {
            id,
            owner_username: "me".into(),
            ownerless: false,
            name: format!("Workflow {id}"),
            description: String::new(),
            description_html: String::new(),
            configuration,
            my_role: None,
        }
    }

    /// A remote source.
    ///
    /// # Arguments
    /// * `url` - repository address
    /// * `version` - pinned version
    fn remote(url: &str, version: Option<&str>) -> Source {
        Source::Remote(RemoteSource::new(
            url.into(),
            version.map(String::from),
            None,
        ))
    }

    /// Same source and version is installed, another version is reported with the old one, and
    /// a workflow at the listed version wins over one at another version.
    #[test]
    fn matches_by_engine_source_and_version() {
        let entry = entry();
        assert_eq!(
            InstalledState::of(&entry, &[]),
            InstalledState::NotInstalled
        );
        let same = workflow(
            1,
            Engine::Nextflow,
            remote("https://github.com/Lab/Tool.git", Some("v2.0.0")),
        );
        assert_eq!(
            InstalledState::of(&entry, std::slice::from_ref(&same)),
            InstalledState::Installed { workflow_id: 1 }
        );
        let older = workflow(
            2,
            Engine::Nextflow,
            remote("https://github.com/lab/tool", Some("v1.0.0")),
        );
        assert_eq!(
            InstalledState::of(&entry, std::slice::from_ref(&older)),
            InstalledState::DifferentVersion {
                workflow_id: 2,
                installed: Some("v1.0.0".into())
            }
        );
        assert_eq!(
            InstalledState::of(&entry, &[older, same]),
            InstalledState::Installed { workflow_id: 1 }
        );
        let floating = workflow(
            3,
            Engine::Nextflow,
            remote("https://github.com/lab/tool", None),
        );
        assert_eq!(
            InstalledState::of(&entry, &[floating]),
            InstalledState::DifferentVersion {
                workflow_id: 3,
                installed: None
            }
        );
    }

    /// Another engine, another repository or a local source is not the entry.
    #[test]
    fn other_workflows_do_not_match() {
        let entry = entry();
        let others = [
            workflow(
                1,
                Engine::Snakemake,
                remote("https://github.com/lab/tool", Some("v2.0.0")),
            ),
            workflow(
                2,
                Engine::Nextflow,
                remote("https://github.com/lab/other", Some("v2.0.0")),
            ),
            workflow(3, Engine::Nextflow, Source::Local(LocalSource::default())),
            workflow(
                4,
                Engine::Nextflow,
                Source::NfCore(NfCoreSource::new("tool".into(), Some("v2.0.0".into()))),
            ),
        ];
        assert_eq!(
            InstalledState::of(&entry, &others),
            InstalledState::NotInstalled
        );
    }

    /// nf-core entries match by pipeline name, with or without the prefix.
    #[test]
    fn nf_core_matches_by_pipeline() {
        let mut entry = entry();
        entry.source_kind = HubSourceKind::NfCore;
        entry.source = "rnaseq".into();
        entry.version = "3.14.0".into();
        let workflow = workflow(
            5,
            Engine::Nextflow,
            Source::NfCore(NfCoreSource::new(
                "nf-core/rnaseq".into(),
                Some("3.14.0".into()),
            )),
        );
        assert_eq!(
            InstalledState::of(&entry, &[workflow]),
            InstalledState::Installed { workflow_id: 5 }
        );
    }
}
