//! Helpers for tests that need a hub: entry and index files, and a hub on disk.

use macworp_core::hub::{FORMAT_VERSION, HubEntry};
use macworp_core::workflow_configuration::{
    WorkflowConfiguration,
    exchange::ExportedWorkflow,
    source::{RemoteSource, Source as WorkflowSource},
};
use sha2::{Digest, Sha256};

/// A valid entry as file content.
///
/// # Arguments
/// * `version` - version the remote source is pinned to (a branch name makes the entry invalid)
pub(crate) fn entry_file(version: &str) -> Vec<u8> {
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = WorkflowSource::Remote(RemoteSource::new(
        "https://github.com/lab/pipeline".into(),
        Some(version.into()),
        Some("main.nf".into()),
    ));
    *configuration.contact_email_mut() = Some("curator@uni-bochum.de".into());
    HubEntry {
        format_version: FORMAT_VERSION,
        title: "Pipeline".into(),
        summary: "Does something useful.".into(),
        tags: vec!["qc".into()],
        license: "MIT".into(),
        maintainers: vec!["Some Lab".into()],
        export: ExportedWorkflow::export("Pipeline", "", &configuration),
    }
    .to_json()
    .into_bytes()
}

/// The index file listing the given entries.
///
/// # Arguments
/// * `entries` - id and file content of each entry; the checksum is computed from the content
pub(crate) fn index_file(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let lines: Vec<_> = entries
        .iter()
        .map(|(id, content)| {
            let entry = HubEntry::from_json(content).expect("a parsable entry");
            serde_json::to_value(
                entry
                    .index_entry(id, &format!("{:x}", Sha256::digest(content)))
                    .expect("an indexable entry"),
            )
            .unwrap()
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({"format_version": 1, "entries": lines})).unwrap()
}

#[cfg(feature = "integration")]
/// Writes a hub into a directory: `index.json` and one `entries/<id>.json` per entry.
///
/// # Arguments
/// * `directory` - where to write
/// * `entries` - id and file content of each entry
pub(crate) fn write_hub(directory: &std::path::Path, entries: &[(&str, &[u8])]) {
    std::fs::create_dir_all(directory.join("entries")).unwrap();
    for (id, content) in entries {
        std::fs::write(directory.join(format!("entries/{id}.json")), content).unwrap();
    }
    std::fs::write(directory.join("index.json"), index_file(entries)).unwrap();
}
