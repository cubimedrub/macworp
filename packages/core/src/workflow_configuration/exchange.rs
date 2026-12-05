//! Export and import of a workflow integration as a JSON file.
//!
//! The file is the same JSON as the database column and the API payloads (one linter and one
//! schema for everything), wrapped with a format version, the name and the description. Nothing
//! machine- or user-specific is exported: no id, owner, shares or runs, no location of a local
//! workflow, no absolute path defaults. An imported file is untrusted input, see
//! [`ExportedWorkflow::from_json`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{
    WorkflowConfiguration,
    parameters::{Parameter, parameter::IsParameterWithValue},
    source::{LocalSource, Source},
};

/// Version written to and accepted from export files.
pub const FORMAT_VERSION: u32 = 1;

/// Ending of export file names.
pub const FILE_SUFFIX: &str = ".macworp-wf-integration.json";

/// Largest accepted export file, in bytes. Real files are a few kilobytes.
pub const MAX_FILE_BYTES: usize = 256 * 1024;

/// Keys of the wrapper object, anything else is rejected.
const WRAPPER_KEYS: &[&str] = &["format_version", "name", "description", "configuration"];

/// Keys of the configuration object, anything else is rejected (nested objects are checked by
/// their own types; `deny_unknown_fields` does not work with the flattened path parameter).
const CONFIGURATION_KEYS: &[&str] = &[
    "engine",
    "engine_parameters",
    "source",
    "dynamic_parameters",
    "fixed_parameters",
    "cleanup_on_success",
    "engine_version",
    "images",
    "no_image_pull",
    "host_images",
    "contact_email",
    "contact_name",
    "container_runtimes",
];

/// Why a file could not be read as an exported workflow.
#[derive(Debug, Error, PartialEq)]
pub enum ImportError {
    /// The file is larger than [`MAX_FILE_BYTES`]
    #[error("The file is larger than {} KiB", MAX_FILE_BYTES / 1024)]
    TooLarge,
    /// The file is not JSON of the expected shape (message of the parser)
    #[error("The file is not a valid workflow export: {0}")]
    Malformed(String),
    /// The file has another `format_version` than [`FORMAT_VERSION`]
    #[error("Unsupported export format version {0}, expected {FORMAT_VERSION}")]
    UnsupportedVersion(u64),
    /// A key the format does not define (key name)
    #[error("Unknown field `{0}`")]
    UnknownField(String),
}

/// A workflow integration as written to a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportedWorkflow {
    /// Version of this format, see [`FORMAT_VERSION`]
    pub format_version: u32,
    /// Name of the integration
    pub name: String,
    /// Description (Markdown)
    pub description: String,
    /// The configuration without machine-specific values, see [`Self::export`]
    pub configuration: WorkflowConfiguration,
}

impl ExportedWorkflow {
    /// Builds the export of a stored workflow, without what only makes sense on this machine.
    ///
    /// # Arguments
    /// * `name` - name of the integration
    /// * `description` - description (Markdown) of the integration
    /// * `configuration` - the stored configuration; a local source loses its `location` (the
    ///   placeholder takes its place, the importer picks a folder), `Path` defaults that are
    ///   absolute or leave the project are dropped
    pub fn export(name: &str, description: &str, configuration: &WorkflowConfiguration) -> Self {
        let mut configuration = configuration.clone();
        if let Source::Local(local) = configuration.source_mut() {
            *local = LocalSource::new(
                LocalSource::default().location().clone(),
                local.script().clone(),
            );
        }
        strip_path_defaults(configuration.fixed_parameters_mut());
        strip_path_defaults(configuration.dynamic_parameters_mut());
        Self {
            format_version: FORMAT_VERSION,
            name: name.to_string(),
            description: description.to_string(),
            configuration,
        }
    }

    /// The file content: pretty-printed JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an export is always serializable")
    }

    /// Reads an export file. Only the shape is checked here (size, JSON, format version, unknown
    /// keys); the caller still has to run the validators of the editor on the result and may not
    /// trust any value in it.
    ///
    /// # Arguments
    /// * `bytes` - content of the file
    pub fn from_json(bytes: &[u8]) -> Result<Self, ImportError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(ImportError::TooLarge);
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| ImportError::Malformed(e.to_string()))?;
        let object = value
            .as_object()
            .ok_or_else(|| ImportError::Malformed("expected an object".into()))?;
        check_keys(object, WRAPPER_KEYS)?;
        match object.get("format_version").and_then(|v| v.as_u64()) {
            Some(version) if version == u64::from(FORMAT_VERSION) => {}
            Some(version) => return Err(ImportError::UnsupportedVersion(version)),
            None => return Err(ImportError::Malformed("missing `format_version`".into())),
        }
        if let Some(configuration) = object.get("configuration").and_then(|v| v.as_object()) {
            check_keys(configuration, CONFIGURATION_KEYS)?;
        }
        serde_json::from_value(value).map_err(|e| ImportError::Malformed(e.to_string()))
    }

    /// Suggested file name for the export: the workflow name made safe as a file name on every
    /// system, plus [`FILE_SUFFIX`]. Letters (also non-ASCII), digits, spaces and most
    /// punctuation stay; `/ \ : * ? " < > |` and control characters become `_`, runs of
    /// whitespace one space, leading and trailing dots and spaces are removed, the name is cut
    /// to 100 characters and a name Windows reserves (`CON`, `NUL`, ...) gets a `_` appended.
    /// `workflow` is used if nothing is left.
    pub fn file_name(&self) -> String {
        const RESERVED: &[&str] = &[
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ];
        let replaced: String = self
            .name
            .chars()
            .map(|c| {
                if c.is_control() || "/\\:*?\"<>|".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
        let limited: String = collapsed.chars().take(100).collect();
        let mut stem = limited.trim_matches(['.', ' ']).to_string();
        if stem.is_empty() {
            stem = "workflow".into();
        }
        if RESERVED.contains(&stem.to_uppercase().as_str()) {
            stem.push('_');
        }
        format!("{stem}{FILE_SUFFIX}")
    }

    /// Whether the importer has to choose the location of the workflow (a local source).
    pub fn needs_location(&self) -> bool {
        self.configuration.source().is_local()
    }
}

/// Fails on the first key of `object` that is not in `allowed`.
fn check_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
) -> Result<(), ImportError> {
    match object.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(ImportError::UnknownField(key.clone())),
        None => Ok(()),
    }
}

/// Applies [`strip_unportable_defaults`] to every `Path` parameter of a list.
///
/// # Arguments
/// * `parameters` - fixed or dynamic parameters of a configuration
fn strip_path_defaults(parameters: &mut [Parameter]) {
    for parameter in parameters {
        if let Parameter::Path(path) = parameter {
            strip_unportable_defaults(path.value_mut());
        }
    }
}

/// Removes absolute and project-escaping paths from a default value; an empty rest is unset.
fn strip_unportable_defaults(value: &mut Option<Vec<std::path::PathBuf>>) {
    if let Some(paths) = value {
        paths.retain(|p| !p.has_root() && crate::paths::is_confined(p));
        if paths.is_empty() {
            *value = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;
    use crate::workflow_configuration::{
        parameters::path::Path as PathParameter, source::RemoteSource,
    };

    fn path_parameter(name: &str, default: &[&str]) -> Parameter {
        let mut parameter = PathParameter::new(name.into(), name.into(), String::new());
        *parameter.value_mut() = Some(default.iter().map(PathBuf::from).collect());
        Parameter::Path(parameter)
    }

    fn local_configuration() -> WorkflowConfiguration {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.source_mut() = Source::Local(LocalSource::new(
            PathBuf::from("/home/me/secret/flow"),
            PathBuf::from("main.nf"),
        ));
        configuration.dynamic_parameters_mut().push(path_parameter(
            "reads",
            &["data/a.fq", "/etc/passwd", "../x"],
        ));
        configuration
            .fixed_parameters_mut()
            .push(path_parameter("only_absolute", &["/abs"]));
        configuration
    }

    /// The location of a local workflow and unportable path defaults never reach the file.
    #[test]
    fn export_drops_machine_specific_values() {
        let exported = ExportedWorkflow::export("w", "d", &local_configuration());
        let json = exported.to_json();
        assert!(!json.contains("secret"), "{json}");
        assert!(!json.contains("/etc/passwd"), "{json}");
        assert!(exported.needs_location());
        let Parameter::Path(reads) = &exported.configuration.dynamic_parameters()[0] else {
            panic!("path parameter");
        };
        assert_eq!(reads.value(), Some(&vec![PathBuf::from("data/a.fq")]));
        let Parameter::Path(only) = &exported.configuration.fixed_parameters()[0] else {
            panic!("path parameter");
        };
        assert_eq!(only.value(), None);
    }

    /// A remote workflow survives export and import unchanged.
    #[test]
    fn remote_round_trip_is_identical() {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.source_mut() = Source::Remote(RemoteSource::new(
            "https://github.com/a/b".into(),
            Some("v1.0".into()),
            None,
        ));
        configuration
            .dynamic_parameters_mut()
            .push(path_parameter("reads", &["data/a.fq"]));
        let exported = ExportedWorkflow::export("name", "desc", &configuration);
        let imported = ExportedWorkflow::from_json(exported.to_json().as_bytes()).unwrap();
        assert_eq!(imported, exported);
        assert_eq!(imported.configuration, configuration);
        assert!(!imported.needs_location());
    }

    #[test]
    fn rejects_other_versions_and_unknown_fields() {
        let good = ExportedWorkflow::export("w", "d", &WorkflowConfiguration::default());
        let mut value = serde_json::to_value(&good).unwrap();

        value["format_version"] = json!(2);
        assert_eq!(
            ExportedWorkflow::from_json(value.to_string().as_bytes()),
            Err(ImportError::UnsupportedVersion(2))
        );

        let mut value = serde_json::to_value(&good).unwrap();
        value["owner"] = json!("root");
        assert_eq!(
            ExportedWorkflow::from_json(value.to_string().as_bytes()),
            Err(ImportError::UnknownField("owner".into()))
        );

        let mut value = serde_json::to_value(&good).unwrap();
        value["configuration"]["run_as"] = json!("root");
        assert_eq!(
            ExportedWorkflow::from_json(value.to_string().as_bytes()),
            Err(ImportError::UnknownField("run_as".into()))
        );
    }

    /// The workflow name is the file name, made safe for every file system.
    #[test]
    fn file_name_is_the_sanitized_name() {
        let name = |n: &str| {
            ExportedWorkflow::export(n, "", &WorkflowConfiguration::default()).file_name()
        };
        assert_eq!(
            name("RNA-seq: Pipeline v2"),
            "RNA-seq_ Pipeline v2.macworp-wf-integration.json"
        );
        assert_eq!(
            name("../../etc/passwd"),
            "_.._etc_passwd.macworp-wf-integration.json"
        );
        assert_eq!(name("  a   b  "), "a b.macworp-wf-integration.json");
        assert_eq!(name("日本語"), "日本語.macworp-wf-integration.json");
        assert_eq!(name("con"), "con_.macworp-wf-integration.json");
        assert_eq!(name("..."), "workflow.macworp-wf-integration.json");
        assert_eq!(name(&"a".repeat(300)).len(), 100 + FILE_SUFFIX.len());
    }

    #[test]
    fn rejects_oversized_and_malformed_files() {
        assert_eq!(
            ExportedWorkflow::from_json(&vec![b' '; MAX_FILE_BYTES + 1]),
            Err(ImportError::TooLarge)
        );
        assert!(matches!(
            ExportedWorkflow::from_json(b"not json"),
            Err(ImportError::Malformed(_))
        ));
        assert!(matches!(
            ExportedWorkflow::from_json(b"[]"),
            Err(ImportError::Malformed(_))
        ));
        assert!(matches!(
            ExportedWorkflow::from_json(b"{\"name\":\"x\"}"),
            Err(ImportError::UnknownField(_)) | Err(ImportError::Malformed(_))
        ));
    }
}
