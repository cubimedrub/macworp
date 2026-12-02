//! Colour theme (dark or light) of the UI: the value, its persistence hook and the toggle.
//!
//! The CSS side lives in `design/rub-design.css`: it switches all colours on the `data-bs-theme`
//! attribute of `<html>`. This module keeps that attribute in sync with the user's choice, which
//! is remembered through [`IsStorage`] (browser local storage on the web, a TOML file on the
//! desktop).

use std::fmt::{self, Display};
use std::str::FromStr;

use crate::components::icon::{Icon, IconName};
use dioxus::prelude::*;

use crate::storage::IsStorage;

/// Colour theme of the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Dark background, the default
    #[default]
    Dark,
    /// Light background
    Light,
}

impl Theme {
    /// The other theme.
    pub fn toggled(self) -> Self {
        match self {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        }
    }

    /// Value of the `data-bs-theme` attribute and of the stored setting.
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }
}

impl Display for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stored theme name that is neither `dark` nor `light`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownTheme(pub String);

impl Display for UnknownTheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown theme `{}`", self.0)
    }
}

impl std::error::Error for UnknownTheme {}

impl FromStr for Theme {
    type Err = UnknownTheme;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "dark" => Ok(Theme::Dark),
            "light" => Ok(Theme::Light),
            other => Err(UnknownTheme(other.to_string())),
        }
    }
}

/// Creates the shared theme signal from the stored choice (dark if nothing valid is stored) and
/// keeps the `data-bs-theme` attribute of `<html>` in sync with it. Call once in the root component,
/// after the storage context is provided; without storage the default theme is used.
///
/// # Arguments
///
/// * `S` - the storage type of the platform
pub fn use_theme_provider<S: IsStorage + 'static>() -> Signal<Theme> {
    let storage = try_use_context::<Signal<S>>();
    let theme = use_context_provider(|| {
        Signal::new(
            storage
                .and_then(|storage| storage.read().theme().ok())
                .unwrap_or_default(),
        )
    });
    use_effect(move || {
        let value = theme().as_str();
        // Also keeps the browser's own widgets (scrollbars, form controls) in the matching scheme.
        document::eval(&format!(
            "document.documentElement.setAttribute('data-bs-theme', '{value}');"
        ));
    });
    theme
}

/// Two-state switch between dark and light that stores the choice.
#[component]
pub fn ThemeToggle<S: IsStorage + 'static>() -> Element {
    let mut theme = use_context::<Signal<Theme>>();
    let mut storage = use_context::<Signal<S>>();

    let choose = Callback::new(move |choice: Theme| {
        theme.set(choice);
        if let Err(err) = storage.write().set_theme(choice) {
            tracing::warn!("Failed to remember the theme: {err}");
        }
    });

    let button_class = |active: bool| {
        if active {
            "btn btn-sm btn-primary"
        } else {
            "btn btn-sm btn-outline-secondary"
        }
    };

    rsx! {
        div {
            class: "btn-group",
            role: "group",
            aria_label: "Colour theme",
            button {
                r#type: "button",
                class: button_class(theme() == Theme::Dark),
                aria_pressed: (theme() == Theme::Dark).to_string(),
                onclick: move |_| choose.call(Theme::Dark),
                Icon { name: IconName::Moon, class: "me-1" }
                "Dark"
            }
            button {
                r#type: "button",
                class: button_class(theme() == Theme::Light),
                aria_pressed: (theme() == Theme::Light).to_string(),
                onclick: move |_| choose.call(Theme::Light),
                Icon { name: IconName::Sun, class: "me-1" }
                "Light"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dark is the default so a fresh install starts dark.
    #[test]
    fn default_is_dark() {
        assert_eq!(Theme::default(), Theme::Dark);
    }

    /// Stored names parse back to the same theme.
    #[test]
    fn round_trips_through_text() {
        for theme in [Theme::Dark, Theme::Light] {
            assert_eq!(theme.as_str().parse::<Theme>(), Ok(theme));
        }
    }

    /// A damaged stored value is an error, not silently a theme.
    #[test]
    fn rejects_unknown_names() {
        assert_eq!(
            "sepia".parse::<Theme>(),
            Err(UnknownTheme("sepia".to_string()))
        );
    }

    /// Toggling twice returns to the start.
    #[test]
    fn toggles_back() {
        assert_eq!(Theme::Dark.toggled().toggled(), Theme::Dark);
        assert_eq!(Theme::Dark.toggled(), Theme::Light);
    }
}
