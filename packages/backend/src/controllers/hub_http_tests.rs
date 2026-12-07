use http::{Method, StatusCode};

use crate::{
    hub::test_support::{entry_file, write_hub},
    test_support::{TestApp, WORKER_PASSWORD},
};

/// An app whose hub is a directory with the entry `pipeline` (pinned, valid) and `branch` (an
/// entry that breaks the hub rules because it follows a branch). The directory lives as long as
/// the returned guard.
async fn app_with_hub() -> (TestApp, tempfile::TempDir) {
    let hub = tempfile::tempdir().unwrap();
    write_hub(
        hub.path(),
        &[
            ("pipeline", &entry_file("v1.2.0")),
            ("branch", &entry_file("main")),
        ],
    );
    let path = hub.path().display().to_string();
    let app = TestApp::new_with(move |configuration| *configuration.hub_url_mut() = path).await;
    (app, hub)
}

/// The catalog lists the entries, an entry is shown in full, and the hub is marked unofficial.
#[tokio::test]
async fn catalog_and_entry_are_served() {
    let (app, _hub) = app_with_hub().await;
    let alice = app.user("alice").await;

    let (status, body) = app.get(&alice, "/hub/index").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["official"], false);
    assert_eq!(body["stale"], false);
    let ids: Vec<_> = body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["pipeline", "branch"]);
    assert_eq!(body["entries"][0]["version"], "v1.2.0");

    let (status, body) = app.get(&alice, "/hub/entry/pipeline").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], "pipeline");
    assert_eq!(body["entry"]["license"], "MIT");
    assert_eq!(body["entry"]["export"]["name"], "Pipeline");

    let (status, body) = app.get(&alice, "/utilities/features").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["hub_enabled"], true);
}

/// Installing creates a private workflow owned by the installer, equal to the entry's export.
#[tokio::test]
async fn install_creates_a_private_workflow() {
    let (app, _hub) = app_with_hub().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;

    let (status, body) = app.post(&alice, "/hub/install/pipeline", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["needs_location"], false);
    assert_eq!(body["workflow"]["name"], "Pipeline");
    assert_eq!(body["workflow"]["my_role"], "Owner");
    assert_eq!(body["workflow"]["owner_username"], "alice");
    let id = body["workflow"]["id"].as_i64().unwrap();
    let (_, entry) = app.get(&alice, "/hub/entry/pipeline").await;
    assert_eq!(
        body["workflow"]["configuration"],
        entry["entry"]["export"]["configuration"]
    );

    let (status, _) = app
        .get(&bob, &format!("/workflow-integrations/edit/{id}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = app.get(&bob, "/workflow-integrations/index").await;
    assert!(list.as_array().unwrap().is_empty());
    let (_, list) = app.get(&alice, "/workflow-integrations/index").await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

/// An entry that breaks a rule is not shown and not installed, nothing is created.
#[tokio::test]
async fn entries_that_break_the_rules_are_refused() {
    let (app, _hub) = app_with_hub().await;
    let alice = app.user("alice").await;

    let (status, _) = app.get(&alice, "/hub/entry/branch").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let (status, _) = app.post(&alice, "/hub/install/branch", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let (_, list) = app.get(&alice, "/workflow-integrations/index").await;
    assert!(list.as_array().unwrap().is_empty());
}

/// An entry whose file was changed after the index was made is refused.
#[tokio::test]
async fn changed_entry_file_is_refused() {
    let (app, hub) = app_with_hub().await;
    let alice = app.user("alice").await;
    std::fs::write(
        hub.path().join("entries/pipeline.json"),
        entry_file("v9.9.9"),
    )
    .unwrap();
    let (status, _) = app.post(&alice, "/hub/install/pipeline", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
}

/// Unknown ids and ids that could address another file are not found.
#[tokio::test]
async fn unknown_ids_are_not_found() {
    let (app, _hub) = app_with_hub().await;
    let alice = app.user("alice").await;
    for id in ["nope", "Pipeline", "a.b", "..", "-x"] {
        let (status, _) = app.get(&alice, &format!("/hub/entry/{id}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}");
        let (status, _) = app.post(&alice, &format!("/hub/install/{id}"), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}");
    }
}

/// Every hub endpoint needs a signed-in user: no token is a 400, the worker a 403.
#[tokio::test]
async fn endpoints_need_a_user() {
    let (app, _hub) = app_with_hub().await;
    for (method, uri) in [
        (Method::GET, "/hub/index"),
        (Method::GET, "/hub/entry/pipeline"),
        (Method::POST, "/hub/install/pipeline"),
        (Method::GET, "/utilities/features"),
    ] {
        let (status, _) = app.send(None, method.clone(), uri, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        let (status, _) = app.send_as_worker(WORKER_PASSWORD, method, uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
}

/// With the hub turned off every hub endpoint is 423 (not 404, which means an unknown entry)
/// and the features say so.
#[tokio::test]
async fn disabled_hub_is_locked() {
    let app = TestApp::new_with(|configuration| *configuration.hub_url_mut() = String::new()).await;
    let alice = app.user("alice").await;
    for (method, uri) in [
        (Method::GET, "/hub/index"),
        (Method::GET, "/hub/entry/pipeline"),
        (Method::POST, "/hub/install/pipeline"),
    ] {
        let (status, _) = app.send(Some(&alice), method, uri, None).await;
        assert_eq!(status, StatusCode::LOCKED, "{uri}");
    }
    let (_, body) = app.get(&alice, "/utilities/features").await;
    assert_eq!(body["hub_enabled"], false);
}

/// A hub that cannot be read and has no cached index is unavailable.
#[tokio::test]
async fn unreachable_hub_is_unavailable() {
    let app = TestApp::new_with(|configuration| {
        // absolute on every platform (`/nonexistent/...` is not absolute on Windows)
        *configuration.hub_url_mut() = std::env::temp_dir()
            .join("nonexistent-macworp-hub")
            .to_string_lossy()
            .into_owned();
    })
    .await;
    let alice = app.user("alice").await;
    let (status, _) = app.get(&alice, "/hub/index").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let (status, _) = app.post(&alice, "/hub/install/pipeline", None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}
