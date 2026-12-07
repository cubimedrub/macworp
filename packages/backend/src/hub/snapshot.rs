//! The hub index at one point in time.

use std::sync::Arc;

use macworp_core::hub::HubIndex;
use serde::{Deserialize, Serialize};

/// The index as fetched, with the time of the fetch; this is what the cache file holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Unix seconds of the fetch
    pub fetched_at: u64,
    /// The validated index
    pub index: HubIndex,
}

/// A snapshot and whether it is older than a refresh attempt that failed.
#[derive(Clone, Debug)]
pub struct Served {
    /// The index to show
    pub snapshot: Arc<Snapshot>,
    /// A refresh failed, so this copy may be out of date (offline, hub down, rate limited)
    pub stale: bool,
}
