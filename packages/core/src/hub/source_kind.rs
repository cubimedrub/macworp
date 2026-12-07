//! The kinds of source a hub entry installs from.

use serde::{Deserialize, Serialize};

/// What kind of source a catalog entry installs from. Hub entries are limited to the two kinds
/// that name a public repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubSourceKind {
    /// A git repository at a pinned tag or commit
    Remote,
    /// An nf-core pipeline at a pinned release
    NfCore,
}
