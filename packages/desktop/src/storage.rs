use std::path::PathBuf;

use macworp_ui_core::storage::IsStorage;
use macworp_ui_core::{render_setting::AutoRender, theme::Theme};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Name of the file in the app data directory that remembers the user's display choices.
const FILE_NAME: &str = "ui.toml";

/// Why the display choices could not be saved.
#[derive(Clone, Debug, Error)]
pub enum Error {
    /// Writing the preferences file failed
    #[error("Failed to save `{path}`: {message}")]
    Save {
        /// File that could not be written
        path: PathBuf,
        /// Reason reported by the operating system
        message: String,
    },
}

/// Display choices that survive a restart, stored as TOML.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct Preferences {
    /// Colour theme name (`dark` or `light`); absent means the default
    theme: Option<String>,
    /// Which result files are rendered automatically (see `AutoRender`); absent means the default
    auto_render: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Storage {
    jwt: Option<String>,
    /// Kept for the trait only: the desktop has no sharing, so nothing lists "all"
    show_all: bool,
    /// Where the display choices are saved
    preferences_path: PathBuf,
    /// Display choices as last read or written
    preferences: Preferences,
}

impl Storage {
    /// Creates the storage; the display choices are read from the app data directory (a missing
    /// or damaged file means defaults, it must never stop the app from starting).
    ///
    /// # Arguments
    ///
    /// * `directory` - app data directory holding `ui.toml`
    pub fn new(directory: &std::path::Path) -> Self {
        let preferences_path = directory.join(FILE_NAME);
        let preferences = std::fs::read_to_string(&preferences_path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            jwt: None,
            show_all: false,
            preferences_path,
            preferences,
        }
    }
}

impl Storage {
    /// Writes the display choices to `ui.toml`.
    fn save_preferences(&self) -> Result<(), Error> {
        let text = toml::to_string(&self.preferences).map_err(|error| Error::Save {
            path: self.preferences_path.clone(),
            message: error.to_string(),
        })?;
        std::fs::write(&self.preferences_path, text).map_err(|error| Error::Save {
            path: self.preferences_path.clone(),
            message: error.to_string(),
        })
    }
}

impl IsStorage for Storage {
    type Error = Error;

    fn jwt(&self) -> Result<Option<String>, Self::Error> {
        Ok(self.jwt.clone())
    }

    fn show_all(&self) -> Result<bool, Self::Error> {
        Ok(self.show_all)
    }

    fn set_show_all(&mut self, show_all: bool) -> Result<(), Self::Error> {
        self.show_all = show_all;
        Ok(())
    }

    fn set_jwt(&mut self, jwt: Option<String>) -> Result<(), Self::Error> {
        self.jwt = jwt;
        Ok(())
    }

    fn theme(&self) -> Result<Theme, Self::Error> {
        Ok(self
            .preferences
            .theme
            .as_deref()
            .and_then(|name| name.parse().ok())
            .unwrap_or_default())
    }

    fn set_theme(&mut self, theme: Theme) -> Result<(), Self::Error> {
        self.preferences.theme = Some(theme.as_str().to_string());
        self.save_preferences()
    }

    fn auto_render(&self) -> Result<AutoRender, Self::Error> {
        Ok(self
            .preferences
            .auto_render
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or_default())
    }

    fn set_auto_render(&mut self, auto_render: AutoRender) -> Result<(), Self::Error> {
        self.preferences.auto_render = Some(auto_render.to_string());
        self.save_preferences()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory starts with the dark default.
    #[test]
    fn theme_defaults_to_dark() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(Storage::new(directory.path()).theme().unwrap(), Theme::Dark);
    }

    /// The chosen theme is written to `ui.toml` and read back by a new storage (a restart).
    #[test]
    fn theme_survives_restart() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::new(directory.path());
        storage.set_theme(Theme::Light).unwrap();
        assert_eq!(
            Storage::new(directory.path()).theme().unwrap(),
            Theme::Light
        );
        let text = std::fs::read_to_string(directory.path().join(FILE_NAME)).unwrap();
        assert!(text.contains("theme = \"light\""), "{text}");
    }

    /// The auto-render choice is written next to the theme and read back after a restart; without
    /// one the default (up to 1 MiB) applies.
    #[test]
    fn auto_render_survives_restart() {
        let directory = tempfile::tempdir().unwrap();
        let mut storage = Storage::new(directory.path());
        assert_eq!(storage.auto_render().unwrap(), AutoRender::default());
        storage.set_auto_render(AutoRender::UpTo(2048)).unwrap();
        storage.set_theme(Theme::Light).unwrap();
        let restarted = Storage::new(directory.path());
        assert_eq!(restarted.auto_render().unwrap(), AutoRender::UpTo(2048));
        assert_eq!(restarted.theme().unwrap(), Theme::Light);
        let text = std::fs::read_to_string(directory.path().join(FILE_NAME)).unwrap();
        assert!(text.contains("auto_render = \"up-to:2048\""), "{text}");
    }

    /// A damaged file falls back to defaults instead of failing.
    #[test]
    fn damaged_file_means_default() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join(FILE_NAME), "theme = [").unwrap();
        assert_eq!(Storage::new(directory.path()).theme().unwrap(), Theme::Dark);
    }
}
