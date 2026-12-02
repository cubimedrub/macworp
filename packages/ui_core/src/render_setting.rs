//! The user's choice of which result files the page renders by itself, and its stored form.
//!
//! Rendering a big file (a table, a plot, a PDF) can freeze the page, so the user decides: render
//! nothing automatically, everything, or files up to a size. A file that is not rendered
//! automatically can still be shown on request or downloaded. The choice is remembered through
//! [`IsStorage`](crate::storage::IsStorage), like the theme.

use std::fmt::{self, Display};
use std::str::FromStr;

/// Size up to which files are rendered automatically if the user never chose: 1 MiB.
pub const DEFAULT_AUTO_RENDER_BYTES: u64 = 1024 * 1024;

/// Which result files are rendered in the page without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoRender {
    /// No file; every result waits for a click on "Show"
    Nothing,
    /// Every file, whatever its size
    Everything,
    /// Files of at most this many bytes
    UpTo(u64),
}

impl Default for AutoRender {
    fn default() -> Self {
        Self::UpTo(DEFAULT_AUTO_RENDER_BYTES)
    }
}

impl AutoRender {
    /// Whether a file of `size` bytes is rendered without being asked to.
    ///
    /// # Arguments
    /// * `size` - Size of the file in bytes
    pub fn should_render(self, size: u64) -> bool {
        match self {
            Self::Nothing => false,
            Self::Everything => true,
            Self::UpTo(limit) => size <= limit,
        }
    }
}

impl Display for AutoRender {
    /// The stored form: `nothing`, `everything` or `up-to:<bytes>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nothing => f.write_str("nothing"),
            Self::Everything => f.write_str("everything"),
            Self::UpTo(limit) => write!(f, "up-to:{limit}"),
        }
    }
}

/// A stored value that is not a valid [`AutoRender`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAutoRender(pub String);

impl Display for UnknownAutoRender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown auto-render setting `{}`", self.0)
    }
}

impl std::error::Error for UnknownAutoRender {}

impl FromStr for AutoRender {
    type Err = UnknownAutoRender;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "nothing" => Ok(Self::Nothing),
            "everything" => Ok(Self::Everything),
            other => other
                .strip_prefix("up-to:")
                .and_then(|bytes| bytes.parse().ok())
                .map(Self::UpTo)
                .ok_or_else(|| UnknownAutoRender(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three choices decide as named, a limit includes files of exactly its size.
    #[test]
    fn choices_decide_by_size() {
        assert!(!AutoRender::Nothing.should_render(0));
        assert!(AutoRender::Everything.should_render(u64::MAX));
        assert!(AutoRender::UpTo(10).should_render(10));
        assert!(!AutoRender::UpTo(10).should_render(11));
    }

    /// The default renders up to 1 MiB.
    #[test]
    fn default_is_one_mebibyte() {
        assert_eq!(AutoRender::default(), AutoRender::UpTo(1024 * 1024));
    }

    /// Every choice survives its stored form; garbage is rejected.
    #[test]
    fn stored_form_round_trips() {
        for choice in [
            AutoRender::Nothing,
            AutoRender::Everything,
            AutoRender::UpTo(0),
            AutoRender::UpTo(5 * 1024 * 1024),
        ] {
            assert_eq!(choice.to_string().parse::<AutoRender>(), Ok(choice));
        }
        for bad in ["", "all", "up-to:", "up-to:-1", "up-to:1.5"] {
            assert!(bad.parse::<AutoRender>().is_err(), "{bad}");
        }
    }
}
