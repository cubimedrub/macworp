//! A hub directory on disk: `entries/<id>.json` and the generated `index.json`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use macworp_core::hub::{FORMAT_VERSION, HubEntry, HubIndex, validate_id};
use sha2::{Digest, Sha256};

use crate::problem::Problem;

/// Name of the folder with the entry files.
pub const ENTRIES_DIRECTORY: &str = "entries";

/// Name of the generated index file.
pub const INDEX_FILE: &str = "index.json";

/// An entry that was read and passed every rule.
#[derive(Clone, Debug)]
pub struct LoadedEntry {
    /// Id of the entry (the file name without `.json`)
    pub id: String,
    /// Lowercase hex SHA-256 of the file as stored
    pub sha256: String,
    /// The entry
    pub entry: HubEntry,
}

/// The root of a hub repository checkout.
#[derive(Clone, Debug)]
pub struct HubDirectory {
    /// Directory holding `entries/` and `index.json`
    root: PathBuf,
}

impl HubDirectory {
    /// Opens a hub directory; nothing is read yet.
    ///
    /// # Arguments
    /// * `root` - directory holding `entries/` and `index.json`
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Reads every entry file and applies the rules of the hub to it ([`HubEntry::check`]). A
    /// file in `entries/` that is not `<valid id>.json`, an unreadable or malformed file, a rule
    /// violation and a title used twice are problems; all of them are collected.
    pub fn entries(&self) -> Result<Vec<LoadedEntry>, Vec<Problem>> {
        let directory = self.root.join(ENTRIES_DIRECTORY);
        let reader = fs::read_dir(&directory).map_err(|error| {
            vec![Problem::new(
                ENTRIES_DIRECTORY,
                format!("cannot read the folder: {error}"),
            )]
        })?;
        let mut files: Vec<PathBuf> = reader
            .filter_map(|item| item.ok().map(|i| i.path()))
            .collect();
        files.sort();

        let mut problems = Vec::new();
        let mut loaded = Vec::new();
        for path in files {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let file = format!("{ENTRIES_DIRECTORY}/{name}");
            if name.starts_with('.') {
                continue; // `.gitkeep` and friends
            }
            let Some(id) = name.strip_suffix(".json") else {
                problems.push(Problem::new(file, "only `<id>.json` files belong here"));
                continue;
            };
            if let Err(error) = validate_id(id) {
                problems.push(Problem::new(file, error.to_string()));
                continue;
            }
            match Self::load(&path, id) {
                Ok(entry) => loaded.push(entry),
                Err(message) => problems.push(Problem::new(file, message)),
            }
        }

        let mut titles: HashMap<String, String> = HashMap::new();
        for entry in &loaded {
            if let Some(other) = titles.insert(entry.entry.title.to_lowercase(), entry.id.clone()) {
                problems.push(Problem::new(
                    format!("{ENTRIES_DIRECTORY}/{}.json", entry.id),
                    format!("the title is already used by `{other}`"),
                ));
            }
        }
        if problems.is_empty() {
            Ok(loaded)
        } else {
            Err(problems)
        }
    }

    /// Reads and checks one entry file.
    ///
    /// # Arguments
    /// * `path` - the file
    /// * `id` - its id, already validated
    fn load(path: &Path, id: &str) -> Result<LoadedEntry, String> {
        let bytes = fs::read(path).map_err(|error| format!("cannot read the file: {error}"))?;
        let entry = HubEntry::from_json(&bytes).map_err(|error| error.to_string())?;
        entry.check().map_err(|error| error.to_string())?;
        Ok(LoadedEntry {
            id: id.to_string(),
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            entry,
        })
    }

    /// The index of the entries as it has to be stored: sorted by id, pretty-printed, one
    /// trailing newline.
    ///
    /// # Arguments
    /// * `entries` - the entries that passed [`Self::entries`]
    pub fn index_content(entries: &[LoadedEntry]) -> Result<String, Vec<Problem>> {
        let mut lines = Vec::new();
        let mut problems = Vec::new();
        for loaded in entries {
            match loaded.entry.index_entry(&loaded.id, &loaded.sha256) {
                Some(line) => lines.push(line),
                None => problems.push(Problem::new(
                    format!("{ENTRIES_DIRECTORY}/{}.json", loaded.id),
                    "cannot be listed in the index (source or contact missing)",
                )),
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        lines.sort_by(|a, b| a.id.cmp(&b.id));
        let index = HubIndex {
            format_version: FORMAT_VERSION,
            entries: lines,
        };
        let mut content =
            serde_json::to_string_pretty(&index).expect("an index is always serializable");
        content.push('\n');
        // What is written must be accepted by the readers
        HubIndex::from_json(content.as_bytes())
            .map_err(|error| vec![Problem::new(INDEX_FILE, error.to_string())])?;
        Ok(content)
    }

    /// Writes `index.json` for the given entries.
    ///
    /// # Arguments
    /// * `entries` - the entries that passed [`Self::entries`]
    pub fn write_index(&self, entries: &[LoadedEntry]) -> Result<(), Vec<Problem>> {
        let content = Self::index_content(entries)?;
        fs::write(self.root.join(INDEX_FILE), content)
            .map_err(|error| vec![Problem::new(INDEX_FILE, format!("cannot write: {error}"))])
    }

    /// Checks that `index.json` is exactly what [`Self::write_index`] would write.
    ///
    /// # Arguments
    /// * `entries` - the entries that passed [`Self::entries`]
    pub fn check_index_current(&self, entries: &[LoadedEntry]) -> Result<(), Vec<Problem>> {
        let expected = Self::index_content(entries)?;
        match fs::read_to_string(self.root.join(INDEX_FILE)) {
            Ok(actual) if actual == expected => Ok(()),
            Ok(_) => Err(vec![Problem::new(
                INDEX_FILE,
                "is out of date, run `macworp-hub-validate index`",
            )]),
            Err(error) => Err(vec![Problem::new(
                INDEX_FILE,
                format!("cannot read: {error}"),
            )]),
        }
    }
}
