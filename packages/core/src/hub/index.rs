//! The index of a hub.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{FORMAT_VERSION, error::HubError, index_entry::HubIndexEntry, validation::validate_id};

/// Largest accepted index file, in bytes.
pub const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;

/// Most entries an index may list.
pub const MAX_INDEX_ENTRIES: usize = 5000;

/// The index of a hub (`index.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubIndex {
    /// Version of the hub format, see [`FORMAT_VERSION`]
    pub format_version: u32,
    /// All entries
    pub entries: Vec<HubIndexEntry>,
}

impl HubIndex {
    /// Reads an index file: size, JSON, unknown keys, format version, at most
    /// [`MAX_INDEX_ENTRIES`] entries, valid and unique ids, a 64-digit hex checksum per entry.
    ///
    /// # Arguments
    /// * `bytes` - content of the file
    pub fn from_json(bytes: &[u8]) -> Result<Self, HubError> {
        if bytes.len() > MAX_INDEX_BYTES {
            return Err(HubError::TooLarge(MAX_INDEX_BYTES));
        }
        let index: Self =
            serde_json::from_slice(bytes).map_err(|e| HubError::Malformed(e.to_string()))?;
        if index.format_version != FORMAT_VERSION {
            return Err(HubError::UnsupportedVersion(index.format_version));
        }
        if index.entries.len() > MAX_INDEX_ENTRIES {
            return Err(HubError::Rule(format!(
                "The index lists more than {MAX_INDEX_ENTRIES} entries"
            )));
        }
        let mut seen = HashSet::new();
        for entry in &index.entries {
            validate_id(&entry.id)?;
            if !seen.insert(entry.id.as_str()) {
                return Err(HubError::Rule(format!("Duplicate id `{}`", entry.id)));
            }
            let checksum_valid = entry.sha256.len() == 64
                && entry
                    .sha256
                    .chars()
                    .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
            if !checksum_valid {
                return Err(HubError::Rule(format!(
                    "The checksum of `{}` is not a lowercase SHA-256 hex digest",
                    entry.id
                )));
            }
        }
        Ok(index)
    }

    /// The line of the entry with this id.
    ///
    /// # Arguments
    /// * `id` - id of the entry
    pub fn find(&self, id: &str) -> Option<&HubIndexEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}

#[cfg(test)]
/// Tests of the index reader.
mod tests {
    use super::*;
    use crate::hub::{entry::tests::valid_entry, source_kind::HubSourceKind};

    /// An index line is built from an entry and the index reader checks ids and checksums.
    #[test]
    fn index_round_trip_and_rules() {
        let checksum = "a".repeat(64);
        let line = valid_entry().index_entry("pipeline", &checksum).unwrap();
        assert_eq!(line.version, "v1.2.0");
        assert_eq!(line.source, "https://github.com/lab/pipeline");
        assert_eq!(line.source_kind, HubSourceKind::Remote);
        let index = HubIndex {
            format_version: FORMAT_VERSION,
            entries: vec![line.clone()],
        };
        let json = serde_json::to_vec(&index).unwrap();
        let read = HubIndex::from_json(&json).unwrap();
        assert_eq!(read, index);
        assert_eq!(read.find("pipeline"), Some(&line));
        assert_eq!(read.find("other"), None);

        let with = |change: &dyn Fn(&mut HubIndex)| {
            let mut index = index.clone();
            change(&mut index);
            HubIndex::from_json(&serde_json::to_vec(&index).unwrap())
        };
        assert!(with(&|i| i.entries[0].id = "../x".into()).is_err());
        assert!(with(&|i| i.entries[0].sha256 = "ABC".into()).is_err());
        assert!(with(&|i| i.entries.push(i.entries[0].clone())).is_err());
        assert!(with(&|i| i.format_version = 9).is_err());
        assert!(matches!(
            HubIndex::from_json(br#"{"format_version":1,"entries":[],"x":1}"#),
            Err(HubError::Malformed(_))
        ));
        assert_eq!(
            HubIndex::from_json(&vec![b' '; MAX_INDEX_BYTES + 1]),
            Err(HubError::TooLarge(MAX_INDEX_BYTES))
        );
    }
}
