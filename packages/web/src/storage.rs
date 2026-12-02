use macworp_ui_core::storage::IsStorage;
use macworp_ui_core::{render_setting::AutoRender, theme::Theme};
use thiserror::Error;

use web_sys::{window, Storage as LocalStorage};

/// Error for stroage access
#[derive(Clone, Debug, Error)]
pub enum Error {
    #[error("Unable to get browser window for storage access")]
    UnableToGetWindows,
    #[error("Failed to access local storage")]
    LocalStorageAccess,
    #[error("No local storage support, please update your browser.")]
    MissingLocalStorageSupport,
}

/// Wrapper around local storage for saving settings
#[derive(Debug, Clone)]
pub struct Storage {
    inner_storage: LocalStorage,
}

impl Storage {
    pub fn new() -> Result<Self, Error> {
        let storage = window()
            .ok_or(Error::UnableToGetWindows)?
            .local_storage()
            .map_err(|_| Error::LocalStorageAccess)?
            .ok_or(Error::MissingLocalStorageSupport)?;

        Ok(Self {
            inner_storage: storage,
        })
    }
}

impl IsStorage for Storage {
    type Error = Error;

    fn jwt(&self) -> Result<Option<String>, Self::Error> {
        self.inner_storage
            .get_item(Self::JWT_KEY)
            .map_err(|_| Error::LocalStorageAccess)
    }

    fn show_all(&self) -> Result<bool, Self::Error> {
        Ok(self
            .inner_storage
            .get_item(Self::SHOW_ALL_KEY)
            .map_err(|_| Error::LocalStorageAccess)?
            .is_some_and(|value| value == "true"))
    }

    fn set_show_all(&mut self, show_all: bool) -> Result<(), Self::Error> {
        if show_all {
            self.inner_storage
                .set_item(Self::SHOW_ALL_KEY, "true")
                .map_err(|_| Error::LocalStorageAccess)
        } else {
            self.inner_storage
                .remove_item(Self::SHOW_ALL_KEY)
                .map_err(|_| Error::LocalStorageAccess)
        }
    }

    fn set_jwt(&mut self, jwt: Option<String>) -> Result<(), Self::Error> {
        match jwt {
            Some(jwt) => self
                .inner_storage
                .set_item(Self::JWT_KEY, &jwt)
                .map_err(|_| Error::LocalStorageAccess),
            None => self
                .inner_storage
                .remove_item(Self::JWT_KEY)
                .map_err(|_| Error::LocalStorageAccess),
        }
    }

    fn theme(&self) -> Result<Theme, Self::Error> {
        Ok(self
            .inner_storage
            .get_item(Self::THEME_KEY)
            .map_err(|_| Error::LocalStorageAccess)?
            .and_then(|value| value.parse().ok())
            .unwrap_or_default())
    }

    fn set_theme(&mut self, theme: Theme) -> Result<(), Self::Error> {
        self.inner_storage
            .set_item(Self::THEME_KEY, theme.as_str())
            .map_err(|_| Error::LocalStorageAccess)
    }

    fn auto_render(&self) -> Result<AutoRender, Self::Error> {
        Ok(self
            .inner_storage
            .get_item(Self::AUTO_RENDER_KEY)
            .map_err(|_| Error::LocalStorageAccess)?
            .and_then(|value| value.parse().ok())
            .unwrap_or_default())
    }

    fn set_auto_render(&mut self, auto_render: AutoRender) -> Result<(), Self::Error> {
        self.inner_storage
            .set_item(Self::AUTO_RENDER_KEY, &auto_render.to_string())
            .map_err(|_| Error::LocalStorageAccess)
    }
}
