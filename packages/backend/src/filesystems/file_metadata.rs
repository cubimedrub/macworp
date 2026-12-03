use std::{
    io::Read,
    path::{Path, PathBuf},
};

use macworp_core::{
    paths::METADATA_EXTENSION,
    responses::{DirectoryViewerResponse, ProjectFileMetadataResponse},
};
use serde::Deserialize;

use crate::filesystems::directory_files::DirectoryFiles;

/// Content of a `.mmdata` sidecar file as a workflow writes it. Every field is optional, unknown
/// fields are ignored.
#[derive(Deserialize)]
struct Sidecar {
    /// Title to show above the result
    header: Option<String>,
    /// Text to show below the title
    description: Option<String>,
    /// Viewer a folder asks for (only read for folders), see
    /// `macworp_core::paths::MULTI_PLOT_VIEWER`
    viewer: Option<String>,
}

/// Metadata of a result file, kept in a sidecar file next to it: `<file name>.mmdata` (the
/// extension is appended to the whole name, so `plot.png` has `plot.png.mmdata`) holding JSON
/// `{"header": "...", "description": "..."}`. Workflows write them to label their results; the
/// sidecars are not shown in directory listings.
pub struct FileMetadata;

impl FileMetadata {
    /// Largest sidecar that is read; a bigger file is treated as if it was not there.
    const LIMIT: usize = 64 * 1024;

    /// Whether `name` (a file name, not a path) is a metadata sidecar.
    ///
    /// # Arguments
    /// * `name` - File name to check
    pub fn is_sidecar_name(name: &str) -> bool {
        name.len() > METADATA_EXTENSION.len() + 1
            && name
                .to_ascii_lowercase()
                .ends_with(&format!(".{METADATA_EXTENSION}"))
    }

    /// Path of the sidecar of `path`.
    ///
    /// # Arguments
    /// * `path` - Path of the result file
    pub fn sidecar_path(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".{METADATA_EXTENSION}"));
        PathBuf::from(name)
    }

    /// What the sidecar of a folder says about showing it, `None` if the sidecar at `sidecar` is
    /// unreadable, oversized or malformed, or names no viewer. Blocking: it runs while a folder is
    /// listed. The caller passes a sidecar it found as a regular file in the listing (never a
    /// symlink).
    ///
    /// # Arguments
    /// * `sidecar` - Path of the sidecar file of the folder (`<folder name>.mmdata`)
    pub fn read_directory_viewer(sidecar: &Path) -> Option<DirectoryViewerResponse> {
        let mut text = String::new();
        std::fs::File::open(sidecar)
            .ok()?
            .take(Self::LIMIT as u64 + 1)
            .read_to_string(&mut text)
            .ok()?;
        Self::parse_directory_viewer(&text)
    }

    /// Parses the content of a folder sidecar, see [`FileMetadata::read_directory_viewer`].
    ///
    /// # Arguments
    /// * `text` - Content of the sidecar
    fn parse_directory_viewer(text: &str) -> Option<DirectoryViewerResponse> {
        if text.len() > Self::LIMIT {
            return None;
        }
        let sidecar = serde_json::from_str::<Sidecar>(text).ok()?;
        let not_blank = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        Some(DirectoryViewerResponse {
            viewer: not_blank(sidecar.viewer)?.trim().to_string(),
            header: not_blank(sidecar.header),
            description: not_blank(sidecar.description),
        })
    }

    /// Metadata of the file at `path` below `base`. A missing, unreadable, oversized or malformed
    /// sidecar, and a missing or blank header, never fail: the header falls back to `shown_path`
    /// and the description is left out, so a broken sidecar cannot hide a result.
    ///
    /// # Arguments
    /// * `base` - Directory the path is confined to
    /// * `path` - Result file, relative to `base`
    /// * `shown_path` - Path to use as header when the sidecar gives none
    pub async fn read(base: &Path, path: &Path, shown_path: &Path) -> ProjectFileMetadataResponse {
        let sidecar =
            match DirectoryFiles::read_text(base, &Self::sidecar_path(path), Self::LIMIT).await {
                Ok(text) => serde_json::from_str::<Sidecar>(&text)
                    .inspect_err(|error| {
                        tracing::warn!("Ignoring malformed metadata of {path:?}: {error}")
                    })
                    .ok(),
                Err(_) => None,
            };
        let (header, description) = sidecar
            .map(|sidecar| (sidecar.header, sidecar.description))
            .unwrap_or_default();
        ProjectFileMetadataResponse {
            header: header
                .filter(|header| !header.trim().is_empty())
                .unwrap_or_else(|| {
                    macworp_core::paths::to_portable(shown_path)
                        .to_string_lossy()
                        .into_owned()
                }),
            description: description.filter(|description| !description.trim().is_empty()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the metadata of `file` in a folder holding the given files.
    ///
    /// # Arguments
    /// * `files` - Names and contents to create
    async fn read_of(files: &[(&str, &str)]) -> ProjectFileMetadataResponse {
        let directory = tempfile::tempdir().unwrap();
        for (name, content) in files {
            std::fs::write(directory.path().join(name), content).unwrap();
        }
        FileMetadata::read(
            directory.path(),
            Path::new("plot.png"),
            Path::new("out/plot.png"),
        )
        .await
    }

    /// Sidecar names are recognised case-insensitively, the bare extension is not a sidecar.
    #[test]
    fn sidecar_names_are_recognised() {
        assert!(FileMetadata::is_sidecar_name("plot.png.mmdata"));
        assert!(FileMetadata::is_sidecar_name("PLOT.MMDATA"));
        assert!(!FileMetadata::is_sidecar_name(".mmdata"));
        assert!(!FileMetadata::is_sidecar_name("plot.png"));
        assert_eq!(
            FileMetadata::sidecar_path(Path::new("out/plot.png")),
            PathBuf::from("out/plot.png.mmdata")
        );
    }

    /// Header and description come from the sidecar.
    #[tokio::test]
    async fn sidecar_gives_header_and_description() {
        let metadata = read_of(&[(
            "plot.png.mmdata",
            r#"{"header": "Coverage", "description": "Reads per base", "other": 1}"#,
        )])
        .await;
        assert_eq!(metadata.header, "Coverage");
        assert_eq!(metadata.description.as_deref(), Some("Reads per base"));
    }

    /// Without a usable sidecar the header is the path and there is no description.
    #[tokio::test]
    async fn missing_or_broken_sidecar_falls_back_to_path() {
        for files in [
            vec![],
            vec![("plot.png.mmdata", "not json")],
            vec![("plot.png.mmdata", r#"{"header": "  ", "description": ""}"#)],
            vec![("plot.png.mmdata", r#"{"header": 3}"#)],
        ] {
            let metadata = read_of(&files).await;
            assert_eq!(metadata.header, "out/plot.png");
            assert_eq!(metadata.description, None);
        }
    }

    /// A header without description (and the reverse) is kept as written.
    #[tokio::test]
    async fn fields_are_independent() {
        let metadata = read_of(&[("plot.png.mmdata", r#"{"description": "only text"}"#)]).await;
        assert_eq!(metadata.header, "out/plot.png");
        assert_eq!(metadata.description.as_deref(), Some("only text"));
    }

    /// A folder sidecar needs a viewer; header and description are optional, blanks are dropped.
    #[test]
    fn folder_sidecar_names_a_viewer() {
        let parsed = FileMetadata::parse_directory_viewer(
            r#"{"viewer": " multi-plot ", "header": "Coverage", "description": " "}"#,
        )
        .unwrap();
        assert_eq!(parsed.viewer, "multi-plot");
        assert_eq!(parsed.header.as_deref(), Some("Coverage"));
        assert_eq!(parsed.description, None);
        for text in [
            "{}",
            r#"{"header": "x"}"#,
            r#"{"viewer": "  "}"#,
            r#"{"viewer": 3}"#,
            "not json",
        ] {
            assert_eq!(FileMetadata::parse_directory_viewer(text), None, "{text}");
        }
        let big = format!(r#"{{"viewer": "{}"}}"#, "x".repeat(FileMetadata::LIMIT));
        assert_eq!(FileMetadata::parse_directory_viewer(&big), None);
    }

    /// A sidecar above the limit is ignored.
    #[tokio::test]
    async fn oversized_sidecar_is_ignored() {
        let big = format!(r#"{{"header": "{}"}}"#, "x".repeat(FileMetadata::LIMIT));
        let metadata = read_of(&[("plot.png.mmdata", &big)]).await;
        assert_eq!(metadata.header, "out/plot.png");
    }
}
