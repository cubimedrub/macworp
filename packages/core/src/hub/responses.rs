//! Answers of the backend's hub endpoints.

use serde::{Deserialize, Serialize};

use super::{HubEntry, HubIndexEntry};

/// The catalog: answer of the hub's index endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubIndexResponse {
    /// One line per entry
    pub entries: Vec<HubIndexEntry>,
    /// Unix seconds the backend read the index
    pub fetched_at: u64,
    /// The index could not be refreshed and an older copy is served
    pub stale: bool,
    /// The hub is the official one; a different hub is the administrator's responsibility and
    /// the UI says so
    pub official: bool,
}

/// One verified entry: answer of the hub's entry endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubEntryResponse {
    /// Id of the entry in the hub
    pub id: String,
    /// The entry, it passed every rule of the hub and matches the checksum of the index
    pub entry: HubEntry,
    /// The hub is the official one
    pub official: bool,
}
