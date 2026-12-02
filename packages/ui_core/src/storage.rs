use std::fmt::Debug;

use crate::{render_setting::AutoRender, theme::Theme};

pub trait IsStorage: Clone + Send + Sync + Debug {
    const JWT_KEY: &str = "jwt";
    /// Key under which the administrator's "Show all" choice is stored
    const SHOW_ALL_KEY: &str = "show_all";
    /// Key under which the colour theme is stored
    const THEME_KEY: &str = "theme";
    /// Key under which the choice of which results are rendered automatically is stored
    const AUTO_RENDER_KEY: &str = "auto_render";

    type Error: std::error::Error + Clone + Send + Sync;

    /// Returns the JWT
    fn jwt(&self) -> Result<Option<String>, Self::Error>;

    /// Sets the JWT
    fn set_jwt(&mut self, jwt: Option<String>) -> Result<(), Self::Error>;

    /// Whether the user chose to list all projects, workflows and groups (administrators only,
    /// see `ShowAll`). `false` if never set.
    fn show_all(&self) -> Result<bool, Self::Error>;

    /// Remembers the "Show all" choice
    fn set_show_all(&mut self, show_all: bool) -> Result<(), Self::Error>;

    /// The chosen colour theme, `Theme::Dark` if never set or not readable
    fn theme(&self) -> Result<Theme, Self::Error>;

    /// Remembers the colour theme
    fn set_theme(&mut self, theme: Theme) -> Result<(), Self::Error>;

    /// Which result files are rendered without asking, [`AutoRender::default`] if never set or
    /// not readable
    fn auto_render(&self) -> Result<AutoRender, Self::Error>;

    /// Remembers which result files are rendered without asking
    fn set_auto_render(&mut self, auto_render: AutoRender) -> Result<(), Self::Error>;
}
