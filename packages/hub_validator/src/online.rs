//! Checks that need the network: the source repository of an entry exists and, for a tag, that
//! the tag exists. Uses `git ls-remote`, so nothing is cloned.

use std::process::Command;

use macworp_core::hub::HubEntry;
use macworp_core::workflow_configuration::source::Source;

/// Checks the source of an entry against its repository.
///
/// # Arguments
/// * `entry` - an entry that already passed [`HubEntry::check`]
pub fn check_source(entry: &HubEntry) -> Result<(), String> {
    match entry.export.configuration.source() {
        Source::Remote(remote) => {
            check_repository(remote.url(), remote.version().map(String::as_str))
        }
        Source::NfCore(nf_core) => {
            let pipeline = nf_core.pipeline();
            let pipeline = pipeline.strip_prefix("nf-core/").unwrap_or(pipeline);
            check_repository(
                &format!("https://github.com/nf-core/{pipeline}"),
                nf_core.version().map(String::as_str),
            )
        }
        Source::Local(_) | Source::Image(_) => Err("not a remote or nf-core source".into()),
    }
}

/// Whether `version` is a full commit hash (which `ls-remote` cannot look up) rather than a tag.
///
/// # Arguments
/// * `version` - a pinned version as accepted by the hub rules
fn is_commit(version: &str) -> bool {
    matches!(version.len(), 40 | 64) && version.chars().all(|c| c.is_ascii_hexdigit())
}

/// Checks that a repository answers and that a tag exists in it.
///
/// # Arguments
/// * `repository` - address of the repository (any address `git ls-remote` accepts)
/// * `version` - the pinned version; a commit hash only needs the repository to answer, a tag
///   has to exist as `refs/tags/<tag>`
pub fn check_repository(repository: &str, version: Option<&str>) -> Result<(), String> {
    let mut command = Command::new("git");
    command
        .args(["ls-remote", "--exit-code"])
        .env("GIT_TERMINAL_PROMPT", "0");
    // `--tags` with explicit patterns: a version that looks like an option cannot get here, the
    // hub rules only accept hashes and version-like tags
    match version {
        Some(tag) if !is_commit(tag) => {
            command.args(["--tags", repository]);
            command.arg(format!("refs/tags/{tag}"));
            command.arg(format!("refs/tags/{tag}^{{}}"));
        }
        _ => {
            command.args(["--heads", repository]);
        }
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(match version {
        Some(tag) if !is_commit(tag) => {
            format!("repository `{repository}` is not reachable or has no tag `{tag}`")
        }
        _ => format!("repository `{repository}` is not reachable"),
    })
}

#[cfg(test)]
/// Tests against a local repository.
mod tests {
    use super::*;

    /// Runs git in `directory`, `false` when git is not installed or fails.
    ///
    /// # Arguments
    /// * `directory` - working directory
    /// * `arguments` - arguments to git
    fn git(directory: &std::path::Path, arguments: &[&str]) -> bool {
        Command::new("git")
            .current_dir(directory)
            .args(["-c", "user.name=t", "-c", "user.email=t@uni-bochum.de"])
            .args(arguments)
            .output()
            .is_ok_and(|output| output.status.success())
    }

    /// A tag must exist, a missing tag and a missing repository fail, a commit hash only needs
    /// the repository.
    #[test]
    fn tag_and_repository_are_checked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        if !(git(path, &["init", "-q", "-b", "main"])
            && git(path, &["commit", "-q", "--allow-empty", "-m", "x"])
            && git(path, &["tag", "v1.0.0"]))
        {
            eprintln!("git is not available, skipping");
            return;
        }
        let repository = path.to_str().unwrap();
        assert_eq!(check_repository(repository, Some("v1.0.0")), Ok(()));
        assert!(check_repository(repository, Some("v2.0.0")).is_err());
        assert_eq!(check_repository(repository, Some(&"a".repeat(40))), Ok(()));
        assert!(check_repository("/nonexistent/repository", Some("v1.0.0")).is_err());
    }
}
