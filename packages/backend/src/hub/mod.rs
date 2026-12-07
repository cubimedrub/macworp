//! Backend side of the workflow integration hub: reads the hub's index and entries (over https
//! or from a local directory), caches the index, and verifies every entry before it is served.
//! The formats and the rules of an entry live in `macworp_core::hub`.

/// `HubClient`: cached, verified access to one hub
mod client;
/// `Error`: why the hub or an entry could not be served
mod error;
/// `HubLocation`: where a hub lives (https base URL or local directory) and its validation
mod location;
/// `Snapshot` and `Served`: the index at one point in time
mod snapshot;
/// `Source`: reads size-limited files from a hub location
mod source;

#[cfg(test)]
/// Entry and index files for tests
pub(crate) mod test_support;

#[cfg(test)]
/// Tests of the cache and the verification, against a local server and a local directory
mod client_tests;

pub use client::HubClient;
pub use error::Error;
pub use location::{DEFAULT_HUB_URL, HubLocation};
pub use snapshot::{Served, Snapshot};
