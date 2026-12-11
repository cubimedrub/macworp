//! Address of the documentation site (GitHub Pages, built from `docs/`, see
//! `.github/workflows/docs.yml`), so the web UI and the desktop app can link to the pages that
//! match their own version.

/// Root of the documentation site; every version is a sub-folder below it.
pub const DOCUMENTATION_ROOT: &str = "https://cubimedrub.github.io/macworp/";

/// Address of the documentation for this build of the UI.
///
/// A release build points to the folder of its own version (`v<version>/`, created when the
/// release tag is pushed); a debug build points to `latest/`, as an unreleased version has no
/// folder of its own.
pub fn documentation_url() -> String {
    documentation_url_for(env!("CARGO_PKG_VERSION"), cfg!(debug_assertions))
}

/// Builds the documentation address for a version.
///
/// # Arguments
///
/// * `version` - the version of the application, without a leading `v`
/// * `unreleased` - `true` for a development build, which has no documentation of its own
fn documentation_url_for(version: &str, unreleased: bool) -> String {
    if unreleased {
        format!("{DOCUMENTATION_ROOT}latest/")
    } else {
        format!("{DOCUMENTATION_ROOT}v{version}/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release build links to the folder named after its version.
    #[test]
    fn release_build_links_to_its_version() {
        assert_eq!(
            documentation_url_for("1.2.3", false),
            "https://cubimedrub.github.io/macworp/v1.2.3/"
        );
    }

    /// A development build links to the newest release.
    #[test]
    fn development_build_links_to_latest() {
        assert_eq!(
            documentation_url_for("1.2.3", true),
            "https://cubimedrub.github.io/macworp/latest/"
        );
    }
}
