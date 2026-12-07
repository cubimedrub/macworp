//! The kinds of source a hub entry installs from.

use serde::{Deserialize, Serialize};

use crate::workflow_configuration::source::Source;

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

impl HubSourceKind {
    /// The kind of a source and a normalized name that identifies what it points at: the
    /// repository address in lowercase without trailing `/` or `.git`, or the nf-core pipeline
    /// name without the `nf-core/` prefix. Two sources with the same kind and name are the same
    /// workflow (at possibly different versions). `None` for sources the hub does not offer.
    ///
    /// # Arguments
    /// * `source` - the source of a workflow
    pub fn identify(source: &Source) -> Option<(Self, String)> {
        match source {
            Source::Remote(remote) => {
                let url = remote.url().trim().trim_end_matches('/').to_lowercase();
                let url = url.strip_suffix(".git").unwrap_or(&url).to_string();
                Some((Self::Remote, url))
            }
            Source::NfCore(nf_core) => {
                let pipeline = nf_core.pipeline().trim();
                let pipeline = pipeline.strip_prefix("nf-core/").unwrap_or(pipeline);
                Some((Self::NfCore, pipeline.to_lowercase()))
            }
            Source::Local(_) | Source::Image(_) => None,
        }
    }
}

#[cfg(test)]
/// Tests of the source identification.
mod tests {
    use super::*;
    use crate::workflow_configuration::source::{LocalSource, NfCoreSource, RemoteSource};

    /// Spellings of one repository or pipeline give one name.
    #[test]
    fn identify_normalizes_names() {
        let remote = |url: &str| {
            HubSourceKind::identify(&Source::Remote(RemoteSource::new(url.into(), None, None)))
        };
        let expected = Some((
            HubSourceKind::Remote,
            "https://github.com/lab/tool".to_string(),
        ));
        assert_eq!(remote("https://github.com/lab/tool"), expected);
        assert_eq!(remote("https://GitHub.com/Lab/Tool.git"), expected);
        assert_eq!(remote(" https://github.com/lab/tool/ "), expected);
        let nf_core = |name: &str| {
            HubSourceKind::identify(&Source::NfCore(NfCoreSource::new(name.into(), None)))
        };
        let expected = Some((HubSourceKind::NfCore, "rnaseq".to_string()));
        assert_eq!(nf_core("rnaseq"), expected);
        assert_eq!(nf_core("nf-core/rnaseq"), expected);
        assert_eq!(
            HubSourceKind::identify(&Source::Local(LocalSource::default())),
            None
        );
    }
}
