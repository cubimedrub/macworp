//! Where a hub lives and how the configured value is validated.

use std::path::PathBuf;

/// Base URL of the official hub: the raw files of the `main` branch of
/// <https://github.com/cubimedrub/macworp-workflow-hub>.
pub const DEFAULT_HUB_URL: &str =
    "https://raw.githubusercontent.com/cubimedrub/macworp-workflow-hub/main";

/// A hub: files `index.json` and `entries/<id>.json` below a base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubLocation {
    /// An https base URL, files are fetched with the cache
    Remote(String),
    /// An absolute local directory (a checkout of a hub repository, a mirror); read directly,
    /// never cached
    Directory(PathBuf),
}

impl HubLocation {
    /// Parses the configured value. An empty value disables the hub.
    ///
    /// # Arguments
    /// * `value` - the `hub_url` setting: empty, an `https://` base URL (no credentials, query
    ///   or fragment; a trailing `/` is dropped) or an absolute directory path
    pub fn parse(value: &str) -> Result<Option<Self>, String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(None);
        }
        if value.contains("://") {
            let url = reqwest::Url::parse(value).map_err(|e| format!("not a valid URL: {e}"))?;
            if url.scheme() != "https" {
                return Err("only https:// URLs are accepted".into());
            }
            if url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(
                    "the URL must have a host and no credentials, query or fragment".into(),
                );
            }
            return Ok(Some(Self::Remote(value.trim_end_matches('/').to_string())));
        }
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err("give an https:// URL or an absolute directory path".into());
        }
        Ok(Some(Self::Directory(path)))
    }

    /// Whether this is the official hub ([`DEFAULT_HUB_URL`]), the UI points out any other.
    pub fn is_official(&self) -> bool {
        matches!(self, Self::Remote(base) if base == DEFAULT_HUB_URL)
    }
}

#[cfg(test)]
/// Tests of the location parsing.
mod tests {
    use super::*;

    /// An absolute directory path on every platform (`/srv/hub` is not absolute on Windows).
    fn absolute_directory() -> PathBuf {
        std::env::temp_dir().join("hub")
    }

    /// Empty disables, https and absolute paths are accepted, everything else is not.
    #[test]
    fn parse_accepts_only_safe_values() {
        assert_eq!(HubLocation::parse(" "), Ok(None));
        assert_eq!(
            HubLocation::parse("https://example.org/hub/"),
            Ok(Some(HubLocation::Remote("https://example.org/hub".into())))
        );
        let directory = absolute_directory();
        assert_eq!(
            HubLocation::parse(directory.to_str().unwrap()),
            Ok(Some(HubLocation::Directory(directory)))
        );
        for bad in [
            "http://example.org/hub",
            "file:///srv/hub",
            "ftp://example.org",
            "relative/hub",
            "https://user:pw@example.org",
            "https://example.org/hub?x=1",
            "https://example.org/hub#top",
            "https://",
        ] {
            assert!(HubLocation::parse(bad).is_err(), "{bad}");
        }
    }

    /// Only the default URL is official.
    #[test]
    fn official_is_the_default_url() {
        let official = HubLocation::parse(DEFAULT_HUB_URL).unwrap().unwrap();
        assert!(official.is_official());
        assert!(!HubLocation::Remote("https://example.org".into()).is_official());
        assert!(!HubLocation::Directory("/srv/hub".into()).is_official());
    }
}
