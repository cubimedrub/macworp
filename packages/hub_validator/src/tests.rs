use std::{fs, path::Path};

use macworp_core::{
    hub::{FORMAT_VERSION, HubEntry},
    workflow_configuration::{
        WorkflowConfiguration,
        engine::Engine,
        exchange::ExportedWorkflow,
        source::{RemoteSource, Source},
    },
};

use super::*;

/// A valid entry as JSON text.
///
/// # Arguments
/// * `title` - title in the catalog
/// * `version` - version the remote source is pinned to
fn entry_json(title: &str, version: &str) -> String {
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = Source::Remote(RemoteSource::new(
        "https://github.com/lab/pipeline".into(),
        Some(version.into()),
        Some("main.nf".into()),
    ));
    *configuration.contact_email_mut() = Some("curator@uni-bochum.de".into());
    HubEntry {
        format_version: FORMAT_VERSION,
        title: title.into(),
        summary: "Does something useful.".into(),
        tags: vec!["qc".into()],
        license: "MIT".into(),
        maintainers: vec!["Some Lab".into()],
        export: ExportedWorkflow::export(title, "", &configuration),
    }
    .to_json()
}

/// A hub directory with the given files below `entries/`.
///
/// # Arguments
/// * `files` - file name and content of each entry file
fn hub(files: &[(&str, String)]) -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join(ENTRIES_DIRECTORY)).unwrap();
    for (name, content) in files {
        fs::write(directory.path().join(ENTRIES_DIRECTORY).join(name), content).unwrap();
    }
    directory
}

/// The files that have a problem, sorted.
///
/// # Arguments
/// * `result` - result of a check
fn problem_files<T: std::fmt::Debug>(result: Result<T, Vec<Problem>>) -> Vec<String> {
    let mut files: Vec<String> = result
        .expect_err("problems expected")
        .into_iter()
        .map(|problem| problem.file)
        .collect();
    files.sort();
    files
}

/// Valid entries load, the index lists them sorted by id with their checksums and is current
/// after it was written and stale after an entry changed.
#[test]
fn index_is_written_and_checked() {
    let directory = hub(&[
        ("b-tool.json", entry_json("B tool", "v1.0.0")),
        ("a-tool.json", entry_json("A tool", "v2.0.0")),
        (".gitkeep", String::new()),
    ]);
    let hub_directory = HubDirectory::new(directory.path());
    let entries = hub_directory.entries().unwrap();
    assert_eq!(entries.len(), 2);

    assert!(hub_directory.check_index_current(&entries).is_err()); // no index yet
    hub_directory.write_index(&entries).unwrap();
    assert!(hub_directory.check_index_current(&entries).is_ok());
    let index = fs::read_to_string(directory.path().join(INDEX_FILE)).unwrap();
    assert!(index.ends_with("}\n"));
    assert!(index.find("a-tool").unwrap() < index.find("b-tool").unwrap());

    fs::write(
        directory.path().join("entries/a-tool.json"),
        entry_json("A tool", "v2.0.1"),
    )
    .unwrap();
    let changed = hub_directory.entries().unwrap();
    assert!(hub_directory.check_index_current(&changed).is_err());
}

/// Every kind of bad file is reported with its file name; good files next to them are fine.
#[test]
fn problems_name_their_file() {
    let directory = hub(&[
        ("good.json", entry_json("Good", "v1.0.0")),
        ("branch.json", entry_json("Branch", "main")),
        ("Bad_Id.json", entry_json("Other", "v1.0.0")),
        ("notes.txt", "hello".into()),
        ("broken.json", "{".into()),
        ("twin.json", entry_json("good", "v1.0.0")),
    ]);
    assert_eq!(
        problem_files(HubDirectory::new(directory.path()).entries()),
        [
            "entries/Bad_Id.json",
            "entries/branch.json",
            "entries/broken.json",
            "entries/notes.txt",
            "entries/twin.json",
        ]
    );
}

/// A hub without an `entries/` folder is one problem, not a crash.
#[test]
fn missing_entries_folder_is_reported() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        problem_files(HubDirectory::new(directory.path()).entries()),
        ["entries"]
    );
}

/// The annotation escapes what GitHub treats as control characters.
#[test]
fn annotation_escapes_newlines() {
    let problem = Problem::new("entries/x.json", "100% wrong\nsecond line");
    assert_eq!(
        problem.annotation(),
        "::error file=entries/x.json::100%25 wrong%0Asecond line"
    );
    assert_eq!(
        problem.to_string(),
        "entries/x.json: 100% wrong\nsecond line"
    );
}

/// The sample hub shipped in `hub_template/example` passes every rule and its index is current,
/// so the sample never rots.
#[test]
fn shipped_example_hub_is_valid() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hub_template/example");
    let hub_directory = HubDirectory::new(example);
    let entries = hub_directory.entries().unwrap();
    assert!(entries.len() >= 3);
    let engines: std::collections::HashSet<Engine> = entries
        .iter()
        .map(|loaded| loaded.entry.export.configuration.engine().clone())
        .collect();
    assert!(
        engines.len() >= 2,
        "the sample should cover several engines"
    );
    hub_directory.check_index_current(&entries).unwrap();
}
