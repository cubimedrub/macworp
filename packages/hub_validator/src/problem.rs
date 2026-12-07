//! A finding of the validator.

use std::fmt;

/// Something in a hub directory that must be fixed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// File the problem belongs to, relative to the hub directory (`entries/x.json`, `index.json`)
    pub file: String,
    /// What is wrong
    pub message: String,
}

impl Problem {
    /// Creates a problem.
    ///
    /// # Arguments
    /// * `file` - file the problem belongs to, relative to the hub directory
    /// * `message` - what is wrong
    pub fn new(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            message: message.into(),
        }
    }

    /// The problem as a GitHub Actions annotation, which shows up on the pull request.
    pub fn annotation(&self) -> String {
        // Newlines and `%` have to be escaped in workflow commands
        let message = self
            .message
            .replace('%', "%25")
            .replace('\r', "%0D")
            .replace('\n', "%0A");
        format!("::error file={}::{message}", self.file)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.file, self.message)
    }
}
