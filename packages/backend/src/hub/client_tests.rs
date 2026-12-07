use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    extract::{Path as UrlPath, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use macworp_core::hub::{FORMAT_VERSION, HubEntry, HubIndex};
use macworp_core::workflow_configuration::{
    WorkflowConfiguration,
    exchange::ExportedWorkflow,
    source::{RemoteSource, Source as WorkflowSource},
};
use sha2::{Digest, Sha256};

use super::{Error, HubClient, HubLocation, source::Source};

/// A valid entry as file content.
///
/// # Arguments
/// * `version` - version the remote source is pinned to (a branch name makes the entry invalid)
fn entry_file(version: &str) -> Vec<u8> {
    let mut configuration = WorkflowConfiguration::default();
    *configuration.source_mut() = WorkflowSource::Remote(RemoteSource::new(
        "https://github.com/lab/pipeline".into(),
        Some(version.into()),
        Some("main.nf".into()),
    ));
    *configuration.contact_email_mut() = Some("curator@uni-bochum.de".into());
    HubEntry {
        format_version: FORMAT_VERSION,
        title: "Pipeline".into(),
        summary: "Does something useful.".into(),
        tags: vec!["qc".into()],
        license: "MIT".into(),
        maintainers: vec!["Some Lab".into()],
        export: ExportedWorkflow::export("Pipeline", "", &configuration),
    }
    .to_json()
    .into_bytes()
}

/// The index file listing the given entries.
///
/// # Arguments
/// * `entries` - id and file content of each entry; the checksum is computed from the content
fn index_file(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let lines: Vec<_> = entries
        .iter()
        .map(|(id, content)| {
            let entry = HubEntry::from_json(content).expect("a parsable entry");
            serde_json::to_value(
                entry
                    .index_entry(id, &format!("{:x}", Sha256::digest(content)))
                    .expect("an indexable entry"),
            )
            .unwrap()
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({"format_version": 1, "entries": lines})).unwrap()
}

/// Files a test hub serves by path, with a scripted status and a request counter.
struct Upstream {
    /// Base URL of the server
    base: String,
    /// Requests seen
    hits: Arc<AtomicUsize>,
    /// Status to answer with
    status: Arc<AtomicUsize>,
    /// Files by path below the base
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl Upstream {
    /// Starts a server on a free local port.
    ///
    /// # Arguments
    /// * `files` - the files to serve, path below the base to content
    async fn start(files: HashMap<String, Vec<u8>>) -> Self {
        let hits = Arc::new(AtomicUsize::new(0));
        let status = Arc::new(AtomicUsize::new(200));
        let files = Arc::new(Mutex::new(files));
        type Shared = (
            Arc<AtomicUsize>,
            Arc<AtomicUsize>,
            Arc<Mutex<HashMap<String, Vec<u8>>>>,
        );
        let handler = |State((hits, status, files)): State<Shared>,
                       UrlPath(path): UrlPath<String>| async move {
            hits.fetch_add(1, Ordering::SeqCst);
            let code = StatusCode::from_u16(status.load(Ordering::SeqCst) as u16).unwrap();
            if !code.is_success() {
                return code.into_response();
            }
            match files.lock().unwrap().get(&path) {
                Some(content) => content.clone().into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        };
        let app = Router::new().route("/{*path}", get(handler)).with_state((
            hits.clone(),
            status.clone(),
            files.clone(),
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base,
            hits,
            status,
            files,
        }
    }

    /// A hub with one valid entry `pipeline`.
    async fn with_entry() -> Self {
        let entry = entry_file("v1.2.0");
        let index = index_file(&[("pipeline", &entry)]);
        Self::start(HashMap::from([
            ("index.json".to_string(), index),
            ("entries/pipeline.json".to_string(), entry),
        ]))
        .await
    }

    /// A client for this hub.
    ///
    /// # Arguments
    /// * `ttl` - seconds the index is served without a refresh
    /// * `directory` - where the index copy is kept
    fn client(&self, ttl: u64, directory: &Path) -> HubClient {
        HubClient::with_source(
            HubLocation::Remote(self.base.clone()),
            Source::remote(self.base.clone()),
            Duration::from_secs(ttl),
            directory.to_path_buf(),
        )
    }

    /// Requests seen so far.
    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    /// Answers every request with this status from now on.
    fn answer(&self, status: u16) {
        self.status.store(status as usize, Ordering::SeqCst);
    }
}

/// A fresh index is served without a request, an expired one is fetched again.
#[tokio::test]
async fn index_is_cached_for_the_ttl() {
    let upstream = Upstream::with_entry().await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    let served = client.index().await.unwrap();
    assert!(!served.stale);
    assert_eq!(served.snapshot.index.entries.len(), 1);
    client.index().await.unwrap();
    assert_eq!(upstream.hits(), 1);

    let expiring = upstream.client(0, directory.path());
    expiring.index().await.unwrap();
    expiring.index().await.unwrap();
    assert_eq!(upstream.hits(), 3);
}

/// A failing hub serves the last copy, marked stale; also after a restart (from the file).
#[tokio::test]
async fn failing_hub_serves_the_stale_copy() {
    let upstream = Upstream::with_entry().await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(0, directory.path());
    client.index().await.unwrap();
    upstream.answer(500);
    assert!(client.index().await.unwrap().stale);

    let restarted = upstream.client(0, directory.path());
    assert!(restarted.index().await.unwrap().stale);
}

/// Without any copy a failing hub is unavailable, and a bad index is not kept.
#[tokio::test]
async fn no_copy_and_failing_hub_is_unavailable() {
    let upstream = Upstream::with_entry().await;
    upstream.answer(503);
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    assert!(matches!(client.index().await, Err(Error::Unavailable(_))));

    upstream.answer(200);
    upstream
        .files
        .lock()
        .unwrap()
        .insert("index.json".into(), b"not json".to_vec());
    assert!(matches!(client.index().await, Err(Error::Unavailable(_))));
    assert!(!directory.path().join("hub_index.json").exists());
}

/// After a rate limit answer no request is sent until the wait is over.
#[tokio::test]
async fn rate_limit_backs_off() {
    let upstream = Upstream::with_entry().await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(0, directory.path());
    client.index().await.unwrap();
    upstream.answer(429);
    assert!(client.index().await.unwrap().stale);
    let hits = upstream.hits();
    assert!(client.index().await.unwrap().stale);
    assert_eq!(upstream.hits(), hits);
}

/// An index above the size limit is refused while streaming.
#[tokio::test]
async fn oversized_index_is_refused() {
    let upstream = Upstream::start(HashMap::from([(
        "index.json".to_string(),
        vec![b' '; macworp_core::hub::MAX_INDEX_BYTES + 1],
    )]))
    .await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    let Err(Error::Unavailable(reason)) = client.index().await else {
        panic!("the index must be refused");
    };
    assert!(reason.contains("too large"), "{reason}");
}

/// A verified entry is returned and kept: the second call needs no entry request.
#[tokio::test]
async fn entry_is_verified_and_cached() {
    let upstream = Upstream::with_entry().await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    let entry = client.entry("pipeline").await.unwrap();
    assert_eq!(entry.title, "Pipeline");
    assert_eq!(upstream.hits(), 2); // index + entry
    client.entry("pipeline").await.unwrap();
    assert_eq!(upstream.hits(), 2);
}

/// Unknown ids and ids that could address another file are "not found" without a request.
#[tokio::test]
async fn unknown_and_unsafe_ids_are_not_found() {
    let upstream = Upstream::with_entry().await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    for id in ["other", "../index", "a/b", "", "Pipeline"] {
        assert_eq!(
            client.entry(id).await.map(|_| ()),
            Err(Error::NotFound(id.to_string())),
            "{id:?}"
        );
    }
    assert_eq!(upstream.hits(), 1); // only "other" reached the index
}

/// A file that differs from the checksum in the index is rejected.
#[tokio::test]
async fn checksum_mismatch_is_rejected() {
    let upstream = Upstream::with_entry().await;
    upstream
        .files
        .lock()
        .unwrap()
        .insert("entries/pipeline.json".into(), entry_file("v9.9.9"));
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    let Err(Error::Rejected { reason, .. }) = client.entry("pipeline").await else {
        panic!("the entry must be rejected");
    };
    assert!(reason.contains("checksum"), "{reason}");
}

/// An entry that meets the checksum but breaks a rule (a branch instead of a pinned version) is
/// rejected, as is a file that is not an entry at all.
#[tokio::test]
async fn rule_violations_are_rejected() {
    let bad = entry_file("main");
    let garbage = br#"{"format_version":1,"surprise":true}"#.to_vec();
    // the index line of the garbage file is made from a valid entry, only the checksum matters
    let mut index: serde_json::Value =
        serde_json::from_slice(&index_file(&[("branch", &bad)])).unwrap();
    let mut second = index["entries"][0].clone();
    second["id"] = "garbage".into();
    second["sha256"] = format!("{:x}", Sha256::digest(&garbage)).into();
    index["entries"].as_array_mut().unwrap().push(second);
    assert!(HubIndex::from_json(index.to_string().as_bytes()).is_ok());
    let upstream = Upstream::start(HashMap::from([
        ("index.json".to_string(), index.to_string().into_bytes()),
        ("entries/branch.json".to_string(), bad),
        ("entries/garbage.json".to_string(), garbage),
    ]))
    .await;
    let directory = tempfile::tempdir().unwrap();
    let client = upstream.client(3600, directory.path());
    for id in ["branch", "garbage"] {
        assert!(
            matches!(client.entry(id).await, Err(Error::Rejected { .. })),
            "{id}"
        );
    }
}

/// A directory hub is read directly: no cache file, changes show at once, never stale.
#[tokio::test]
async fn directory_hub_is_read_without_cache() {
    let hub = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::create_dir(hub.path().join("entries")).unwrap();
    let entry = entry_file("v1.2.0");
    std::fs::write(hub.path().join("entries/pipeline.json"), &entry).unwrap();
    std::fs::write(
        hub.path().join("index.json"),
        index_file(&[("pipeline", &entry)]),
    )
    .unwrap();
    let location = HubLocation::Directory(hub.path().to_path_buf());
    let client = HubClient::new(
        location,
        Duration::from_secs(3600),
        cache.path().to_path_buf(),
    );
    assert_eq!(client.entry("pipeline").await.unwrap().title, "Pipeline");
    assert!(!client.index().await.unwrap().stale);
    assert!(!cache.path().join("hub_index.json").exists());

    std::fs::write(
        hub.path().join("index.json"),
        br#"{"format_version":1,"entries":[]}"#,
    )
    .unwrap();
    assert_eq!(
        client.index().await.unwrap().snapshot.index.entries.len(),
        0
    );
    std::fs::remove_file(hub.path().join("index.json")).unwrap();
    assert!(matches!(client.index().await, Err(Error::Unavailable(_))));
}
