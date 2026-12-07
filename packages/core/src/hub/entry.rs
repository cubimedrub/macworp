//! A workflow integration in the hub.

use serde::{Deserialize, Serialize};

use super::{
    FORMAT_VERSION,
    error::HubError,
    index_entry::HubIndexEntry,
    source_kind::HubSourceKind,
    validation::{is_placeholder_domain, validate_text},
};
use crate::workflow_configuration::{
    contact, engine::Engine, exchange::ExportedWorkflow, source::Source,
};

/// Largest accepted entry file, in bytes.
pub const MAX_ENTRY_BYTES: usize = 256 * 1024;

/// Longest accepted title, in characters.
pub const TITLE_MAX_LENGTH: usize = 100;

/// Longest accepted summary, in characters.
pub const SUMMARY_MAX_LENGTH: usize = 500;

/// Most tags per entry.
pub const TAGS_MAX_COUNT: usize = 10;

/// Longest accepted tag, in characters.
pub const TAG_MAX_LENGTH: usize = 32;

/// Longest accepted license text (an SPDX identifier such as `MIT` or `Apache-2.0`), in characters.
pub const LICENSE_MAX_LENGTH: usize = 64;

/// Most maintainers per entry.
pub const MAINTAINERS_MAX_COUNT: usize = 10;

/// Longest accepted maintainer name, in characters.
pub const MAINTAINER_MAX_LENGTH: usize = 100;

/// Top-level keys of an entry file, anything else is rejected.
const ENTRY_KEYS: &[&str] = &[
    "format_version",
    "title",
    "summary",
    "tags",
    "license",
    "maintainers",
    "export",
];

/// A workflow integration in the hub: the export format plus the fields of the catalog.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubEntry {
    /// Version of the hub format, see [`FORMAT_VERSION`]
    pub format_version: u32,
    /// Name in the catalog
    pub title: String,
    /// One or two sentences of plain text for the list
    pub summary: String,
    /// Lowercase keywords for filtering
    pub tags: Vec<String>,
    /// SPDX identifier of the licence of the workflow
    pub license: String,
    /// People or institutes that look after the entry in the hub
    pub maintainers: Vec<String>,
    /// The workflow itself; installing imports this
    pub export: ExportedWorkflow,
}

impl HubEntry {
    /// Reads an entry file. Checks the shape only (size, JSON, version, unknown keys, the
    /// strict shape of the nested export); the rules of the hub are in [`Self::check`].
    ///
    /// # Arguments
    /// * `bytes` - content of the file
    pub fn from_json(bytes: &[u8]) -> Result<Self, HubError> {
        if bytes.len() > MAX_ENTRY_BYTES {
            return Err(HubError::TooLarge(MAX_ENTRY_BYTES));
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| HubError::Malformed(e.to_string()))?;
        let object = value
            .as_object()
            .ok_or_else(|| HubError::Malformed("expected an object".into()))?;
        if let Some(unknown) = object
            .keys()
            .find(|key| !ENTRY_KEYS.contains(&key.as_str()))
        {
            return Err(HubError::UnknownField(unknown.clone()));
        }
        // The nested export goes through its own reader, which rejects unknown keys.
        let export = object
            .get("export")
            .ok_or_else(|| HubError::Malformed("missing `export`".into()))?;
        let export_bytes =
            serde_json::to_vec(export).map_err(|e| HubError::Export(e.to_string()))?;
        ExportedWorkflow::from_json(&export_bytes)?;
        let entry: Self =
            serde_json::from_value(value).map_err(|e| HubError::Malformed(e.to_string()))?;
        if entry.format_version != FORMAT_VERSION {
            return Err(HubError::UnsupportedVersion(entry.format_version));
        }
        Ok(entry)
    }

    /// The file content: pretty-printed JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an entry is always serializable")
    }

    /// The kind of source of the workflow, `None` if it is neither remote nor nf-core.
    pub fn source_kind(&self) -> Option<HubSourceKind> {
        HubSourceKind::identify(self.export.configuration.source()).map(|(kind, _)| kind)
    }

    /// The normalized name of what the source points at (see [`HubSourceKind::identify`]),
    /// `None` if it is neither remote nor nf-core.
    pub fn source_name(&self) -> Option<String> {
        HubSourceKind::identify(self.export.configuration.source()).map(|(_, name)| name)
    }

    /// The pinned tag, release or commit of the source, `None` if it has none.
    pub fn version(&self) -> Option<&str> {
        match self.export.configuration.source() {
            Source::Remote(remote) => remote.version().map(String::as_str),
            Source::NfCore(nf_core) => nf_core.version().map(String::as_str),
            Source::Local(_) | Source::Image(_) => None,
        }
    }

    /// Checks every rule of the hub: catalog fields, source and engine, pinned version, public
    /// images only (no builds, no host images), a contact address that is not a placeholder, and
    /// the validators of the workflow editor on the configuration. Returns the first violation.
    pub fn check(&self) -> Result<(), HubError> {
        validate_text("title", &self.title, TITLE_MAX_LENGTH)?;
        validate_text("summary", &self.summary, SUMMARY_MAX_LENGTH)?;
        validate_text("license", &self.license, LICENSE_MAX_LENGTH)?;
        if self.tags.len() > TAGS_MAX_COUNT {
            return Err(HubError::Rule(format!(
                "An entry has at most {TAGS_MAX_COUNT} tags"
            )));
        }
        for tag in &self.tags {
            let valid = !tag.is_empty()
                && tag.len() <= TAG_MAX_LENGTH
                && tag
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !valid {
                return Err(HubError::Rule(format!(
                    "The tag `{tag}` must have 1 to {TAG_MAX_LENGTH} lowercase letters, digits or `-`"
                )));
            }
        }
        if self.maintainers.is_empty() || self.maintainers.len() > MAINTAINERS_MAX_COUNT {
            return Err(HubError::Rule(format!(
                "An entry needs 1 to {MAINTAINERS_MAX_COUNT} maintainers"
            )));
        }
        for maintainer in &self.maintainers {
            validate_text("maintainer", maintainer, MAINTAINER_MAX_LENGTH)?;
        }
        if self.export.name.trim().is_empty() {
            return Err(HubError::Rule("The workflow name must not be empty".into()));
        }

        let configuration = &self.export.configuration;
        if *configuration.engine() == Engine::Container {
            return Err(HubError::Rule(
                "The Container engine is not offered in the hub".into(),
            ));
        }
        match configuration.source() {
            Source::Remote(remote) => {
                if !remote.url().starts_with("https://") {
                    return Err(HubError::Rule(
                        "The source repository must be an https:// URL".into(),
                    ));
                }
                if !remote.is_pinned() {
                    return Err(HubError::Rule(
                        "The source must be pinned to a commit hash or a version tag, not a branch"
                            .into(),
                    ));
                }
            }
            Source::NfCore(nf_core) => {
                if !nf_core.is_pinned() {
                    return Err(HubError::Rule(
                        "The nf-core pipeline must be pinned to a release version".into(),
                    ));
                }
            }
            Source::Local(_) | Source::Image(_) => {
                return Err(HubError::Rule(
                    "Only remote and nf-core sources are offered in the hub".into(),
                ));
            }
        }
        if !configuration
            .source()
            .is_supported_by(configuration.engine())
        {
            return Err(HubError::Rule(format!(
                "The {} engine cannot run this kind of source",
                configuration.engine()
            )));
        }
        if !configuration.images().is_empty() {
            return Err(HubError::Rule(
                "Image builds are not allowed in the hub, use public images".into(),
            ));
        }
        if configuration.no_image_pull() || !configuration.host_images().is_empty() {
            return Err(HubError::Rule(
                "\"No image pull\" and host images are not allowed in the hub".into(),
            ));
        }

        let email = configuration
            .contact_email()
            .ok_or_else(|| HubError::Rule("A contact e-mail address is required".into()))?;
        contact::validate_email(email).map_err(HubError::Rule)?;
        let domain = email
            .rsplit_once('@')
            .map(|(_, domain)| domain)
            .unwrap_or_default();
        if is_placeholder_domain(domain) {
            return Err(HubError::Rule(format!(
                "The contact e-mail domain `{domain}` is a placeholder"
            )));
        }

        configuration.validate_contact().map_err(HubError::Rule)?;
        configuration
            .validate_engine_version()
            .map_err(HubError::Rule)?;
        configuration
            .validate_engine_parameters()
            .map_err(|e| HubError::Rule(e.to_string()))?;
        configuration
            .validate_parameter_names()
            .map_err(HubError::Rule)?;
        configuration
            .validate_script_path()
            .map_err(HubError::Rule)?;
        configuration
            .validate_path_patterns()
            .map_err(HubError::Rule)?;
        configuration
            .validate_container_runtimes()
            .map_err(HubError::Rule)?;
        Ok(())
    }

    /// The line of this entry in the index.
    ///
    /// # Arguments
    /// * `id` - id of the entry (its file name without `.json`), see [`validate_id`]
    /// * `sha256` - lowercase hex SHA-256 of the entry file as stored in the hub
    ///
    /// Returns `None` if the entry has no hub source kind or no contact address; such an entry
    /// fails [`Self::check`] anyway.
    pub fn index_entry(&self, id: &str, sha256: &str) -> Option<HubIndexEntry> {
        Some(HubIndexEntry {
            id: id.to_string(),
            title: self.title.clone(),
            summary: self.summary.clone(),
            tags: self.tags.clone(),
            license: self.license.clone(),
            engine: self.export.configuration.engine().clone(),
            source_kind: self.source_kind()?,
            source: self.source_name()?,
            version: self.version()?.to_string(),
            contact_email: self.export.configuration.contact_email()?.to_string(),
            sha256: sha256.to_string(),
        })
    }
}

#[cfg(test)]
/// Tests of the hub file formats and the entry rules.
pub(super) mod tests {
    use super::*;
    use crate::workflow_configuration::{
        WorkflowConfiguration,
        source::{NfCoreSource, RemoteSource},
    };

    /// An entry that meets every rule.
    pub(in crate::hub) fn valid_entry() -> HubEntry {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.source_mut() = Source::Remote(RemoteSource::new(
            "https://github.com/lab/pipeline".into(),
            Some("v1.2.0".into()),
            Some("main.nf".into()),
        ));
        *configuration.contact_email_mut() = Some("curator@uni-bochum.de".into());
        HubEntry {
            format_version: FORMAT_VERSION,
            title: "Pipeline".into(),
            summary: "Does something useful.".into(),
            tags: vec!["proteomics".into(), "qc".into()],
            license: "MIT".into(),
            maintainers: vec!["Some Lab".into()],
            export: ExportedWorkflow::export("Pipeline", "", &configuration),
        }
    }

    /// Runs `check` on a valid entry changed by `change` and returns the error text.
    fn rejection(change: impl FnOnce(&mut HubEntry)) -> String {
        let mut entry = valid_entry();
        change(&mut entry);
        entry
            .check()
            .expect_err("the entry must be rejected")
            .to_string()
    }

    /// A valid entry passes and survives a write/read round trip.
    #[test]
    fn valid_entry_passes_and_round_trips() {
        let entry = valid_entry();
        assert_eq!(entry.check(), Ok(()));
        assert_eq!(HubEntry::from_json(entry.to_json().as_bytes()), Ok(entry));
    }

    /// An nf-core entry needs a pinned release, a branch-like or missing version fails.
    #[test]
    fn nf_core_entry_needs_a_release() {
        let set = |version: Option<&str>| {
            let mut entry = valid_entry();
            *entry.export.configuration.source_mut() = Source::NfCore(NfCoreSource::new(
                "rnaseq".into(),
                version.map(String::from),
            ));
            entry.check()
        };
        assert_eq!(set(Some("3.14.0")), Ok(()));
        assert!(set(None).is_err());
        assert!(set(Some("dev")).is_err());
    }

    /// Sources and engines the hub does not offer are rejected.
    #[test]
    fn source_and_engine_rules() {
        assert!(
            rejection(|e| *e.export.configuration.source_mut() = Source::Local(Default::default()))
                .contains("remote and nf-core")
        );
        assert!(
            rejection(|e| *e.export.configuration.engine_mut() = Engine::Container)
                .contains("Container")
        );
        // nf-core source on Snakemake is not a supported combination
        assert!(
            rejection(|e| {
                *e.export.configuration.engine_mut() = Engine::Snakemake;
                *e.export.configuration.source_mut() =
                    Source::NfCore(NfCoreSource::new("x".into(), Some("1.0".into())));
            })
            .contains("cannot run")
        );
    }

    /// An unpinned or insecure remote source is rejected.
    #[test]
    fn remote_source_rules() {
        let remote = |url: &str, version: Option<&str>| {
            let url = url.to_string();
            let version = version.map(String::from);
            move |e: &mut HubEntry| {
                *e.export.configuration.source_mut() =
                    Source::Remote(RemoteSource::new(url, version, Some("main.nf".into())));
            }
        };
        assert!(rejection(remote("https://github.com/a/b", Some("main"))).contains("pinned"));
        assert!(rejection(remote("https://github.com/a/b", None)).contains("pinned"));
        assert!(rejection(remote("http://github.com/a/b", Some("v1.0"))).contains("https"));
    }

    /// Builds and host images would make the hub a channel for build code.
    #[test]
    fn images_are_not_allowed() {
        assert!(
            rejection(|e| e.export.configuration.images_mut().push(
                crate::workflow_configuration::images::ImageBuild::new(
                    "Dockerfile".into(),
                    "a/b:1".into()
                )
            ))
            .contains("Image builds")
        );
        assert!(
            rejection(|e| *e.export.configuration.no_image_pull_mut() = true)
                .contains("No image pull")
        );
        assert!(
            rejection(|e| e
                .export
                .configuration
                .host_images_mut()
                .push("a/b:1".into()))
            .contains("No image pull")
        );
    }

    /// The contact is required, valid and not a placeholder.
    #[test]
    fn contact_rules() {
        assert!(
            rejection(|e| *e.export.configuration.contact_email_mut() = None).contains("required")
        );
        assert!(
            rejection(|e| *e.export.configuration.contact_email_mut() = Some("nope".into()))
                .contains("not valid")
        );
        for placeholder in [
            "a@example.com",
            "a@mail.example.org",
            "a@lab.test",
            "a@localhost.local",
        ] {
            assert!(
                rejection(
                    |e| *e.export.configuration.contact_email_mut() = Some(placeholder.into())
                )
                .contains("placeholder"),
                "{placeholder}"
            );
        }
    }

    /// Catalog fields are bounded and must not be blank.
    #[test]
    fn catalog_field_rules() {
        assert!(rejection(|e| e.title = " ".into()).contains("title"));
        assert!(rejection(|e| e.license = String::new()).contains("license"));
        assert!(rejection(|e| e.summary = "x".repeat(SUMMARY_MAX_LENGTH + 1)).contains("summary"));
        assert!(rejection(|e| e.title = "a\u{0007}b".into()).contains("control"));
        assert!(rejection(|e| e.tags = vec!["Upper".into()]).contains("tag"));
        assert!(rejection(|e| e.tags = vec!["a".into(); TAGS_MAX_COUNT + 1]).contains("tags"));
        assert!(rejection(|e| e.maintainers.clear()).contains("maintainers"));
    }

    /// The reader rejects oversized files, unknown keys (also inside the export), other
    /// versions and files that are not an object.
    #[test]
    fn hostile_entry_files() {
        let good = serde_json::to_value(valid_entry()).unwrap();
        let read = |value: &serde_json::Value| HubEntry::from_json(value.to_string().as_bytes());
        assert_eq!(
            HubEntry::from_json(&vec![b' '; MAX_ENTRY_BYTES + 1]),
            Err(HubError::TooLarge(MAX_ENTRY_BYTES))
        );
        assert!(matches!(
            HubEntry::from_json(b"[]"),
            Err(HubError::Malformed(_))
        ));
        let mut value = good.clone();
        value["surprise"] = true.into();
        assert_eq!(read(&value), Err(HubError::UnknownField("surprise".into())));
        let mut value = good.clone();
        value["export"]["configuration"]["surprise"] = true.into();
        assert!(matches!(read(&value), Err(HubError::Export(_))));
        let mut value = good.clone();
        value["format_version"] = 2.into();
        assert_eq!(read(&value), Err(HubError::UnsupportedVersion(2)));
        let mut value = good;
        value.as_object_mut().unwrap().remove("export");
        assert!(matches!(read(&value), Err(HubError::Malformed(_))));
    }
}
