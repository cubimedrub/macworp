use std::path::Path;

/// How the desktop window addresses project files: a custom protocol of the window, served by the
/// app from the embedded backend (see `desktop/src/project_file_protocol.rs`). Provided as a
/// context by the desktop app only; elements that load a URL (`<img>`, `<object>`) use it
/// instead of a backend address with a one-time token, because the desktop webview refuses
/// `file://`, hands `http(s)` frames to the system browser and a one-time token fails when a
/// viewer requests the URL twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFileUrls {
    /// Start of every address, without a trailing slash, e.g. `macworp-file://localhost`
    base: String,
}

impl LocalFileUrls {
    /// Addresses below `base`.
    ///
    /// # Arguments
    /// * `base` - Scheme and host of the protocol, without a trailing slash
    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
        }
    }

    /// Address of a project file: `<base>/<project id>/<path>`, every segment of the path
    /// percent-encoded.
    ///
    /// # Arguments
    /// * `project_id` - The project the file belongs to
    /// * `path` - The file, relative to the project
    pub fn url(&self, project_id: i64, path: &Path) -> String {
        let path = path.to_string_lossy().replace('\\', "/");
        let segments: Vec<_> = path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(|segment| urlencoding::encode(segment).into_owned())
            .collect();
        format!("{}/{project_id}/{}", self.base, segments.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Project id and encoded path segments follow the base.
    #[test]
    fn url_has_project_and_encoded_path() {
        let urls = LocalFileUrls::new("macworp-file://localhost/");
        assert_eq!(
            urls.url(7, Path::new("out/a b#1.png")),
            "macworp-file://localhost/7/out/a%20b%231.png"
        );
    }

    /// Backslashes of a Windows-style relative path become separators.
    #[test]
    fn backslashes_are_separators() {
        let urls = LocalFileUrls::new("http://macworp-file.localhost");
        assert_eq!(
            urls.url(1, Path::new("out\\plot.png")),
            "http://macworp-file.localhost/1/out/plot.png"
        );
    }
}
