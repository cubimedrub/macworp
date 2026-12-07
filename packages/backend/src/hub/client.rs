//! Cached, verified access to one hub.
//!
//! The index is kept in memory and, for a remote hub, in a file below the storage root. A copy
//! younger than the TTL is served without a request; if a refresh fails (offline, rate limited,
//! server error) the last copy is served and marked stale. An entry is only returned when its
//! SHA-256 matches the index and it meets every rule of `macworp_core::hub::HubEntry::check`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use macworp_core::hub::{HubEntry, HubIndex, MAX_ENTRY_BYTES, MAX_INDEX_BYTES, validate_id};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::{
    error::Error,
    location::HubLocation,
    snapshot::{Served, Snapshot},
    source::Source,
};
use crate::nf_core_index::unix_seconds;

/// File name of the persisted index copy.
const CACHE_FILE_NAME: &str = "hub_index.json";

/// Mutable state, guarded by one lock so concurrent requests cause one upstream request.
#[derive(Default)]
struct Inner {
    /// The newest index copy
    loaded: Option<Arc<Snapshot>>,
    /// No request before this time (rate limit answer)
    backoff_until: Option<SystemTime>,
    /// Verified entries by id with the checksum they were verified against
    entries: HashMap<String, (String, Arc<HubEntry>)>,
}

/// Access to one hub.
pub struct HubClient {
    /// Where the hub lives
    location: HubLocation,
    /// Reads files from the location
    source: Source,
    /// How long a fetched index is served without a refresh
    ttl: Duration,
    /// Persisted copy of the index (remote hubs only)
    cache_file: PathBuf,
    /// Cache state
    inner: Mutex<Inner>,
}

impl HubClient {
    /// Creates the access, nothing is read yet.
    ///
    /// # Arguments
    /// * `location` - the validated hub location
    /// * `ttl` - how long a fetched index is served without a refresh
    /// * `cache_directory` - directory for the persisted index copy (created when saving)
    pub fn new(location: HubLocation, ttl: Duration, cache_directory: PathBuf) -> Self {
        let source = Source::new(&location);
        Self::with_source(location, source, ttl, cache_directory)
    }

    /// Creates the access with a prepared reader (tests use a plain-http server).
    ///
    /// # Arguments
    /// * `location` - the hub location, as reported by [`Self::location`]
    /// * `source` - the reader to use
    /// * `ttl` - how long a fetched index is served without a refresh
    /// * `cache_directory` - directory for the persisted index copy
    pub(crate) fn with_source(
        location: HubLocation,
        source: Source,
        ttl: Duration,
        cache_directory: PathBuf,
    ) -> Self {
        Self {
            location,
            source,
            ttl,
            cache_file: cache_directory.join(CACHE_FILE_NAME),
            inner: Mutex::default(),
        }
    }

    /// Where the hub lives, for telling the user whether it is the official one.
    pub fn location(&self) -> &HubLocation {
        &self.location
    }

    /// Returns the index: from memory or file while fresh, otherwise freshly read; the last copy
    /// (marked stale) if reading fails. A directory hub is read on every call and never stale.
    pub async fn index(&self) -> Result<Served, Error> {
        let mut inner = self.inner.lock().await;
        let now = SystemTime::now();
        let cached = self.source.is_remote();
        if cached && inner.loaded.is_none() {
            inner.loaded = self.read_file().await.map(Arc::new);
        }
        if cached
            && let Some(snapshot) = &inner.loaded
            && unix_seconds(now).saturating_sub(snapshot.fetched_at) < self.ttl.as_secs()
        {
            return Ok(Served {
                snapshot: snapshot.clone(),
                stale: false,
            });
        }
        let failure = if inner.backoff_until.is_some_and(|until| until > now) {
            "rate limited, waiting before the next request".to_string()
        } else {
            match self.refresh(now).await {
                Ok(snapshot) => {
                    let snapshot = Arc::new(snapshot);
                    if cached {
                        self.write_file(&snapshot).await;
                    }
                    inner.loaded = Some(snapshot.clone());
                    inner.backoff_until = None;
                    return Ok(Served {
                        snapshot,
                        stale: false,
                    });
                }
                Err((message, backoff)) => {
                    if let Some(backoff) = backoff {
                        inner.backoff_until = Some(now + backoff);
                    }
                    message
                }
            }
        };
        match (&inner.loaded, cached) {
            (Some(snapshot), true) => {
                tracing::warn!("hub index refresh failed, serving the cached copy: {failure}");
                Ok(Served {
                    snapshot: snapshot.clone(),
                    stale: true,
                })
            }
            _ => Err(Error::Unavailable(failure)),
        }
    }

    /// Returns a verified entry: the index must list it, the file must match the listed
    /// checksum, be well formed and meet every rule of the hub. Verified entries are kept in
    /// memory while the index lists the same checksum.
    ///
    /// # Arguments
    /// * `id` - id of the entry; anything that is not a valid id is "not found" and never
    ///   becomes part of a path or URL
    pub async fn entry(&self, id: &str) -> Result<Arc<HubEntry>, Error> {
        if validate_id(id).is_err() {
            return Err(Error::NotFound(id.to_string()));
        }
        let served = self.index().await?;
        let line = served
            .snapshot
            .index
            .find(id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        if let Some((checksum, entry)) = self.inner.lock().await.entries.get(id)
            && *checksum == line.sha256
        {
            return Ok(entry.clone());
        }
        let rejected = |reason: String| Error::Rejected {
            id: id.to_string(),
            reason,
        };
        let bytes = self
            .source
            .read(&format!("entries/{id}.json"), MAX_ENTRY_BYTES)
            .await
            .map_err(|failure| Error::Unavailable(failure.message))?;
        let checksum = format!("{:x}", Sha256::digest(&bytes));
        if checksum != line.sha256 {
            return Err(rejected(
                "the file does not match the checksum in the index".into(),
            ));
        }
        let entry = HubEntry::from_json(&bytes).map_err(|e| rejected(e.to_string()))?;
        entry.check().map_err(|e| rejected(e.to_string()))?;
        let entry = Arc::new(entry);
        self.inner
            .lock()
            .await
            .entries
            .insert(id.to_string(), (checksum, entry.clone()));
        Ok(entry)
    }

    /// Reads and validates the index from the hub. The error carries the message and, for rate
    /// limit answers, the time to wait.
    ///
    /// # Arguments
    /// * `now` - time to record as the fetch time
    async fn refresh(&self, now: SystemTime) -> Result<Snapshot, (String, Option<Duration>)> {
        let bytes = self
            .source
            .read("index.json", MAX_INDEX_BYTES)
            .await
            .map_err(|failure| (failure.message, failure.backoff))?;
        let index =
            HubIndex::from_json(&bytes).map_err(|e| (format!("invalid index: {e}"), None))?;
        Ok(Snapshot {
            fetched_at: unix_seconds(now),
            index,
        })
    }

    /// The persisted copy, if there is a readable one.
    async fn read_file(&self) -> Option<Snapshot> {
        let content = tokio::fs::read(&self.cache_file).await.ok()?;
        serde_json::from_slice(&content).ok()
    }

    /// Persists a snapshot atomically; failures are logged only, the copy stays in memory.
    ///
    /// # Arguments
    /// * `snapshot` - the index to keep
    async fn write_file(&self, snapshot: &Snapshot) {
        let result = async {
            let content = serde_json::to_vec(snapshot).map_err(std::io::Error::other)?;
            if let Some(parent) = self.cache_file.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let temporary = self.cache_file.with_extension("json.tmp");
            tokio::fs::write(&temporary, content).await?;
            tokio::fs::rename(&temporary, &self.cache_file).await
        }
        .await;
        if let Err(e) = result {
            tracing::warn!("Unable to save the hub index copy: {e}");
        }
    }
}
