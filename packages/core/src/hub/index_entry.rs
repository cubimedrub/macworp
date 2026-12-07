//! One line of the hub index.

use serde::{Deserialize, Serialize};

use super::source_kind::HubSourceKind;
use crate::workflow_configuration::engine::Engine;

/// One line of the hub's index: what the list needs without loading every entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubIndexEntry {
    /// Id of the entry, its file `entries/<id>.json`
    pub id: String,
    /// Name in the catalog
    pub title: String,
    /// Short plain-text description
    pub summary: String,
    /// Lowercase keywords
    pub tags: Vec<String>,
    /// SPDX identifier of the licence
    pub license: String,
    /// Engine that runs the workflow
    pub engine: Engine,
    /// Kind of source
    pub source_kind: HubSourceKind,
    /// What the source points at: the repository address or the nf-core pipeline name, normalized
    /// (see [`HubSourceKind::identify`]); the UI matches it against the user's own workflows
    pub source: String,
    /// Pinned tag, release or commit
    pub version: String,
    /// Contact address of the workflow
    pub contact_email: String,
    /// Lowercase hex SHA-256 of the entry file; the client refuses a file that differs
    pub sha256: String,
}
