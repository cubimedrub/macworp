use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use macworp_core::responses::DirectoryViewerResponse;

use crate::filesystems::{errors::Error, file_metadata::FileMetadata};

/// List of files and folder of a project
///
#[derive(Deserialize, Serialize)]
pub struct ProjectContent {
    pub current: PathBuf,
    pub files: Vec<String>,
    pub directories: Vec<String>,
    /// Folders whose sidecar (`<folder name>.mmdata`) names a viewer, by folder name
    #[serde(default)]
    pub directory_viewers: BTreeMap<String, DirectoryViewerResponse>,
}

impl TryFrom<(&PathBuf, &PathBuf)> for ProjectContent {
    type Error = Error;

    fn try_from((project_path, requested_path): (&PathBuf, &PathBuf)) -> Result<Self, Self::Error> {
        if !requested_path.is_dir() {
            return Err(Error::ProjectPathIsFile);
        }

        let mut files = Vec::new();
        let mut directories = Vec::new();
        // Sidecars found as regular files (a symlink is not one), exact names
        let mut sidecars = HashSet::new();

        for entry in requested_path.read_dir()? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();

            // `DirEntry::file_type` does not follow symlinks, so links are skipped
            let file_type = entry.file_type()?;
            if file_type.is_file() {
                // Metadata sidecars only label results and editor leftovers are lock files, none
                // of them is data
                if FileMetadata::is_sidecar_name(&name) {
                    sidecars.insert(name);
                } else if !macworp_core::paths::is_editor_leftover_name(&name) {
                    files.push(name);
                }
            } else if file_type.is_dir() {
                directories.push(name);
            }
        }

        // `read_dir` has no defined order (ext4 differs from APFS and NTFS)
        files.sort();
        directories.sort();

        let directory_viewers = directories
            .iter()
            .filter_map(|name| {
                let sidecar = format!("{name}.{}", macworp_core::paths::METADATA_EXTENSION);
                let viewer = sidecars
                    .contains(&sidecar)
                    .then(|| FileMetadata::read_directory_viewer(&requested_path.join(sidecar)))
                    .flatten()?;
                Some((name.clone(), viewer))
            })
            .collect();

        Ok(ProjectContent {
            files,
            directories,
            directory_viewers,
            current: macworp_core::paths::to_portable(
                requested_path.strip_prefix(project_path).unwrap(),
            ),
        })
    }
}
