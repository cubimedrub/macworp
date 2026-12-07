//! Validator and index generator of a MAcWorP workflow hub repository. The rules are
//! `macworp_core::hub::HubEntry::check`, the same ones the backend applies when it reads an
//! entry, so what passes here is accepted by every MAcWorP server.

/// `HubDirectory`: reading, checking and indexing a hub checkout
mod directory;
/// Checks that need the network
pub mod online;
/// `Problem`: a finding that has to be fixed
mod problem;

pub use directory::{ENTRIES_DIRECTORY, HubDirectory, INDEX_FILE, LoadedEntry};
pub use problem::Problem;

#[cfg(test)]
/// Tests of the directory checks, including the shipped example hub
mod tests;
