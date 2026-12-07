//! Why a hub file or an entry in it is not acceptable.

use thiserror::Error;

use super::FORMAT_VERSION;
use crate::workflow_configuration::exchange::ImportError;

/// Why a hub file or an entry in it is not acceptable.
#[derive(Debug, Error, PartialEq)]
pub enum HubError {
    /// The file is larger than the limit (limit in bytes)
    #[error("The file is larger than {0} bytes")]
    TooLarge(usize),
    /// The file is not JSON of the expected shape (message of the parser)
    #[error("The file is not a valid hub file: {0}")]
    Malformed(String),
    /// The file has another `format_version` than [`FORMAT_VERSION`]
    #[error("Unsupported hub format version {0}, expected {FORMAT_VERSION}")]
    UnsupportedVersion(u32),
    /// A key the format does not define (key name)
    #[error("Unknown field `{0}`")]
    UnknownField(String),
    /// The `export` of an entry is not a valid workflow export
    #[error("The workflow export of the entry is not valid: {0}")]
    Export(String),
    /// A rule of [`HubEntry::check`] or of the index is violated (what is wrong)
    #[error("{0}")]
    Rule(String),
}

impl From<ImportError> for HubError {
    fn from(error: ImportError) -> Self {
        Self::Export(error.to_string())
    }
}
