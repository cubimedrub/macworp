//! The `PATH` the app finds the container engine's command line client with.
//!
//! An app started from Finder, the Dock or Launchpad does not get the login shell's `PATH`, only
//! `/usr/bin:/bin:/usr/sbin:/sbin`. Podman and Docker live elsewhere (Homebrew, the Podman
//! installer, Docker Desktop), so without help the app reports "no container engine" although
//! `podman` works in a terminal.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Folders the container engine clients are installed to on macOS, searched after the folders
/// already on `PATH`.
const MACOS_CLIENT_FOLDERS: [&str; 5] = [
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/opt/podman/bin",
    "/Applications/Docker.app/Contents/Resources/bin",
    // Relative to the user's home folder
    "~/.docker/bin",
];

/// An ordered list of folders searched for programs, as `PATH` holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPath {
    /// Folders in search order, without duplicates
    folders: Vec<PathBuf>,
}

impl SearchPath {
    /// Reads the folders of the `PATH` environment variable of this process.
    pub fn from_environment() -> Self {
        Self::from_value(&env::var_os("PATH").unwrap_or_default())
    }

    /// Splits a `PATH` value.
    ///
    /// # Arguments
    ///
    /// * `value` - `PATH` style value, folders separated by the platform's separator
    pub fn from_value(value: &OsString) -> Self {
        Self {
            folders: env::split_paths(value)
                .filter(|folder| !folder.as_os_str().is_empty())
                .collect(),
        }
    }

    /// Appends the folders that exist and are not on the path yet, keeping the folders already
    /// there in front so the user's own choice of program wins.
    ///
    /// # Arguments
    ///
    /// * `candidates` - folders to append; a leading `~/` stands for `home`
    /// * `home` - the user's home folder, `None` when unknown (then `~/` candidates are skipped)
    /// * `exists` - tells whether a folder exists (the file system in the app, a fake in tests)
    pub fn with_extra(
        mut self,
        candidates: &[&str],
        home: Option<&Path>,
        exists: impl Fn(&Path) -> bool,
    ) -> Self {
        for candidate in candidates {
            let folder = match candidate.strip_prefix("~/") {
                Some(relative) => match home {
                    Some(home) => home.join(relative),
                    None => continue,
                },
                None => PathBuf::from(candidate),
            };
            if !self.folders.contains(&folder) && exists(&folder) {
                self.folders.push(folder);
            }
        }
        self
    }

    /// The folders joined into a `PATH` value, `None` when a folder contains the separator.
    pub fn to_value(&self) -> Option<OsString> {
        env::join_paths(&self.folders).ok()
    }
}

/// Makes the container engine clients findable for an app started outside a terminal (macOS
/// only; elsewhere nothing changes). Must run at the start of `main`, before any thread exists,
/// because it changes the environment of the process and so of every command the app starts.
pub fn extend_for_macos_app() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let home = env::var_os("HOME").map(PathBuf::from);
    let extended = SearchPath::from_environment().with_extra(
        &MACOS_CLIENT_FOLDERS,
        home.as_deref(),
        Path::is_dir,
    );
    if let Some(value) = extended.to_value() {
        // Safe: called first thing in `main`, no other thread reads the environment yet.
        unsafe { env::set_var("PATH", value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Folders on the path stay in front, missing candidates and duplicates are not added, `~/`
    /// resolves against the home folder.
    #[test]
    fn extra_folders_come_last_exist_and_are_unique() {
        let existing = ["/opt/homebrew/bin", "/usr/bin", "/home/u/.docker/bin"];
        // Built with the platform's separator (`:` on Unix, `;` on Windows).
        let path = SearchPath::from_value(&env::join_paths(["/usr/bin", "/bin"]).unwrap());
        let extended = path.with_extra(
            &[
                "/opt/homebrew/bin",
                "/usr/bin",
                "/usr/local/bin",
                "~/.docker/bin",
            ],
            Some(Path::new("/home/u")),
            |folder| existing.iter().any(|known| Path::new(known) == folder),
        );
        assert_eq!(
            extended.to_value().unwrap(),
            env::join_paths([
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                Path::new("/home/u").join(".docker/bin"),
            ])
            .unwrap()
        );
    }

    /// Without a home folder the `~/` candidates are skipped instead of resolving to `~`.
    #[test]
    fn home_candidates_need_a_home_folder() {
        let extended = SearchPath::from_value(&OsString::from("/usr/bin")).with_extra(
            &["~/.docker/bin"],
            None,
            |_| true,
        );
        assert_eq!(extended.to_value().unwrap(), OsString::from("/usr/bin"));
    }
}
