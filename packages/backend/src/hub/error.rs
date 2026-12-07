//! Why the hub or one of its entries could not be served.

use thiserror::Error;

/// Failure of a hub request.
#[derive(Debug, Error, PartialEq)]
pub enum Error {
    /// No usable copy of the index exists and fetching it failed (reason)
    #[error("The hub is not available: {0}")]
    Unavailable(String),
    /// The index has no entry with this id (id)
    #[error("The hub has no entry `{0}`")]
    NotFound(String),
    /// The entry exists but must not be used: checksum mismatch, malformed file or a rule of
    /// the hub is violated
    #[error("The hub entry `{id}` is not acceptable: {reason}")]
    Rejected {
        /// Id of the entry
        id: String,
        /// What is wrong
        reason: String,
    },
}
