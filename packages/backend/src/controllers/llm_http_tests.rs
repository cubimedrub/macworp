use std::sync::{Arc, Mutex};

use axum::{Router, extract::State, http::HeaderMap, response::IntoResponse, routing::post};
use http::{Method, StatusCode, header};
use macworp_core::{
    entities::{LogStream, Role},
    llm::ProviderKind,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::{
    authorization::Principal,
    configuration::Configuration,
    llm::{LlmConfiguration, UserProviders},
    models::{Project, RunLogTable, llm_user_provider::Model as StoredProvider},
    test_support::{TestApp, WORKER_PASSWORD},
};

/// A key secret for the tests.
const SECRET: &str = "0123456789abcdef0123456789abcdef";

/// A long fake API key.
const KEY: &str = "sk-test-0123456789-WXYZ";

/// Sets the `[llm]` section from JSON.
///
/// # Arguments
/// * `configuration` - the configuration to change
/// * `value` - the section as JSON
fn set_llm(configuration: &mut Configuration, value: Value) {
    *configuration.llm_mut() = serde_json::from_value(value).unwrap();
}

/// An app on which users may store keys.
async fn app_with_user_keys() -> TestApp {
    TestApp::new_with(|configuration| {
        set_llm(
            configuration,
            json!({"allow_user_keys": true, "key_secret": SECRET}),
        )
    })
    .await
}

/// The request body that stores a key.
///
/// # Arguments
/// * `kind` - provider kind name
/// * `model` - model name
/// * `key` - API key
fn own(kind: &str, model: &str, key: &str) -> Value {
    json!({"kind": kind, "model": model, "api_key": key})
}

/// Everything is off by default: no provider, no keys, and storing a key is forbidden.
#[tokio::test]
async fn off_by_default() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let (status, body) = app.get(&alice, "/llm/status").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], "none");
    assert_eq!(body["allow_user_keys"], false);
    assert!(body["global"].is_null() && body["own"].is_null());
    let (status, _) = app
        .post(&alice, "/llm/provider", Some(own("openai", "gpt", KEY)))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Without a login (400) and as the worker (403) nothing is answered.
#[tokio::test]
async fn needs_a_user() {
    let app = TestApp::new().await;
    for (method, uri) in [
        (Method::GET, "/llm/status"),
        (Method::POST, "/llm/provider"),
        (Method::POST, "/llm/provider/delete"),
        (Method::POST, "/llm/explain/1"),
    ] {
        let (status, _) = app.send(None, method.clone(), uri, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        let (status, _) = app.send_as_worker(WORKER_PASSWORD, method, uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
}

/// A stored key is used, shown only as a hint, and not stored in clear.
#[tokio::test]
async fn stored_key_is_hidden_and_encrypted() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;

    let (status, body) = app
        .post(
            &alice,
            "/llm/provider",
            Some(own("anthropic", "claude", KEY)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], "own");
    assert_eq!(body["own"]["kind"], "anthropic");
    assert_eq!(body["own"]["model"], "claude");
    assert_eq!(body["own"]["key_hint"], "WXYZ");
    assert!(!body.to_string().contains(KEY));

    let (_, status_body) = app.get(&alice, "/llm/status").await;
    assert!(!status_body.to_string().contains(KEY));

    let row = StoredProvider::of_user(app.state.db(), alice.id)
        .await
        .unwrap()
        .unwrap();
    let stored = format!("{:?}{:?}", row.ciphertext, row.nonce);
    assert!(!String::from_utf8_lossy(&row.ciphertext).contains("sk-test"));
    assert!(!stored.is_empty());

    // Another user sees nothing of it
    let (_, other) = app.get(&bob, "/llm/status").await;
    assert!(other["own"].is_null());
    assert_eq!(other["active"], "none");
}

/// Storing again replaces, removing deletes.
#[tokio::test]
async fn replace_and_remove() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    app.post(&alice, "/llm/provider", Some(own("openai", "a", KEY)))
        .await;
    let (_, body) = app
        .post(&alice, "/llm/provider", Some(own("mistral", "b", KEY)))
        .await;
    assert_eq!(body["own"]["kind"], "mistral");
    let (status, body) = app.post(&alice, "/llm/provider/delete", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["own"].is_null());
    assert_eq!(body["active"], "none");
    assert!(
        StoredProvider::of_user(app.state.db(), alice.id)
            .await
            .unwrap()
            .is_none()
    );
}

/// A web user cannot name a server, and blank settings are refused.
#[tokio::test]
async fn bad_requests_are_refused() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    for (kind, model, key) in [
        ("ollama", "m", KEY),
        ("openai-compatible", "m", KEY),
        ("openai", " ", KEY),
        ("openai", "m", " "),
    ] {
        let (status, body) = app
            .post(&alice, "/llm/provider", Some(own(kind, model, key)))
            .await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{kind} {model} {key}: {body}"
        );
    }
    let (status, _) = app
        .post(&alice, "/llm/provider", Some(own("nonsense", "m", KEY)))
        .await;
    assert!(status.is_client_error());
}

/// The global provider is offered to everybody; an own key wins while user keys are allowed.
#[tokio::test]
async fn global_provider_and_precedence() {
    let app = TestApp::new_with(|configuration| {
        set_llm(
            configuration,
            json!({
                "allow_user_keys": true,
                "key_secret": SECRET,
                "global_provider": {
                    "kind": "ollama", "model": "llama3.2", "base_url": "http://10.1.2.3:11434"
                }
            }),
        )
    })
    .await;
    let alice = app.user("alice").await;
    let (_, body) = app.get(&alice, "/llm/status").await;
    assert_eq!(body["active"], "global");
    assert_eq!(body["global"]["kind"], "ollama");
    assert_eq!(body["global"]["destination"], "10.1.2.3");
    let (_, body) = app
        .post(&alice, "/llm/provider", Some(own("openai", "gpt", KEY)))
        .await;
    assert_eq!(body["active"], "own");
    assert_eq!(body["global"]["model"], "llama3.2");
}

/// When user keys are switched off, a stored key stays but is not used.
#[tokio::test]
async fn stored_key_is_ignored_when_user_keys_are_off() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    app.post(&alice, "/llm/provider", Some(own("openai", "gpt", KEY)))
        .await;
    let off = LlmConfiguration::default();
    let providers = UserProviders::new(app.state.db(), &off, alice.id);
    let status = providers.status().await.unwrap();
    assert_eq!(format!("{:?}", status.active), "None");
    assert!(status.own.is_some());
    assert!(providers.resolve().await.unwrap().is_none());
}

/// A key that cannot be decrypted (the secret changed) is refused, not replaced by the global
/// provider.
#[tokio::test]
async fn unreadable_key_is_not_silently_replaced() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    app.post(&alice, "/llm/provider", Some(own("openai", "gpt", KEY)))
        .await;
    let changed: LlmConfiguration = serde_json::from_value(json!({
        "allow_user_keys": true,
        "key_secret": "fedcba9876543210fedcba9876543210",
        "global_provider": {"kind": "ollama", "model": "m"}
    }))
    .unwrap();
    let providers = UserProviders::new(app.state.db(), &changed, alice.id);
    let error = providers.resolve().await.expect_err("must fail");
    assert!(error.to_string().contains("enter it again"), "{error}");
    // The right secret still opens it
    let right: LlmConfiguration =
        serde_json::from_value(json!({"allow_user_keys": true, "key_secret": SECRET})).unwrap();
    let resolved = UserProviders::new(app.state.db(), &right, alice.id)
        .resolve()
        .await
        .unwrap();
    assert!(resolved.is_some());
}

/// A fake OpenAI-compatible server: records the bodies it receives and streams a short answer,
/// or answers 401 when `reject` is set. Returns its base URL and the recorded bodies.
///
/// # Arguments
/// * `reject` - answer every request with 401
async fn fake_llm(reject: bool) -> (String, Arc<Mutex<Vec<String>>>) {
    const ANSWER: &str = concat!(
        "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Out of \"}}]}\n\n",
        "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"memory.\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n",
    );
    let received = Arc::new(Mutex::new(Vec::new()));
    let handler = move |State(received): State<Arc<Mutex<Vec<String>>>>,
                        _headers: HeaderMap,
                        body: String| async move {
        received.lock().unwrap().push(body);
        if reject {
            return (StatusCode::UNAUTHORIZED, "{}").into_response();
        }
        ([("content-type", "text/event-stream")], ANSWER).into_response()
    };
    let application = Router::new()
        .route("/v1/chat/completions", post(handler))
        .with_state(received.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, application).await.unwrap() });
    (format!("http://{address}/v1/"), received)
}

/// An app whose global provider is the fake server.
///
/// # Arguments
/// * `base_url` - where the fake server listens
/// * `extra` - more `[llm]` settings (merged over the provider)
async fn app_with_fake(base_url: &str, extra: Value) -> TestApp {
    let mut section = json!({
        "global_provider": {
            "kind": ProviderKind::OpenAiCompatible.to_string(),
            "model": "m",
            "base_url": base_url,
        }
    });
    section
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    TestApp::new_with(move |configuration| set_llm(configuration, section)).await
}

/// A run of a new project of `owner`, with `lines` as its log.
///
/// # Arguments
/// * `app` - the app
/// * `owner` - owns the project
/// * `lines` - the log lines
async fn run_with_log(
    app: &TestApp,
    owner: &crate::models::User,
    lines: &[String],
) -> (Project, i64) {
    let project = app.project(owner, "proj").await;
    let workflow = app.workflow(owner, "flow").await;
    let run = app.run(&project, &workflow).await;
    RunLogTable::append(app.state.db(), run.id, LogStream::Stderr, lines, 0)
        .await
        .unwrap();
    (project, run.id)
}

/// The answer streams as text, and what the provider receives is the capped, redacted log tail.
#[tokio::test]
async fn explain_sends_a_redacted_tail_and_streams_the_answer() {
    let (url, received) = fake_llm(false).await;
    let app = app_with_fake(&url, json!({"max_log_bytes": 1024})).await;
    let alice = app.user("alice").await;
    let mut lines: Vec<String> = (0..200)
        .map(|number| format!("line {number:03} ok"))
        .collect();
    lines.insert(0, "FIRST-LINE-MARKER".to_string());
    lines.push(
        "ERROR token=abc123456789 for mail alice@example.org in /home/alice/data".to_string(),
    );
    let (_, run_id) = run_with_log(&app, &alice, &lines).await;

    let (status, headers, body) = app
        .post_raw(&alice, &format!("/llm/explain/{run_id}"))
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(String::from_utf8(body).unwrap(), "Out of memory.");
    assert_eq!(headers[header::CONTENT_TYPE], "text/plain; charset=utf-8");

    let received = received.lock().unwrap();
    assert_eq!(received.len(), 1);
    let sent = &received[0];
    assert!(sent.contains("line 199 ok"), "the end of the log is sent");
    assert!(sent.contains("only its end is shown"));
    assert!(!sent.contains("FIRST-LINE-MARKER"), "the beginning is cut");
    assert!(!sent.contains("abc123456789"), "the token is masked");
    assert!(
        !sent.contains("alice"),
        "the e-mail and home directory are masked"
    );
    assert!(sent.contains("<email>"));
}

/// A user who cannot see the project gets nothing and nothing is sent; a viewer may ask.
#[tokio::test]
async fn explain_needs_the_viewer_role() {
    let (url, received) = fake_llm(false).await;
    let app = app_with_fake(&url, json!({})).await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let (project, run_id) = run_with_log(&app, &alice, &["boom".to_string()]).await;
    let uri = format!("/llm/explain/{run_id}");

    let (status, ..) = app.post_raw(&bob, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(received.lock().unwrap().is_empty());

    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    let (status, ..) = app.post_raw(&bob, &uri).await;
    assert_eq!(status, StatusCode::OK);
    let (status, ..) = app.post_raw(&alice, "/llm/explain/9999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Without a provider nothing is sent and the answer says so.
#[tokio::test]
async fn explain_without_a_provider_is_refused() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    let (_, run_id) = run_with_log(&app, &alice, &["boom".to_string()]).await;
    let (status, _, body) = app
        .post_raw(&alice, &format!("/llm/explain/{run_id}"))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("not set up"));
}

/// The hourly limit applies per user and answers 429 with `Retry-After`.
#[tokio::test]
async fn explain_is_rate_limited_per_user() {
    let (url, received) = fake_llm(false).await;
    let app = app_with_fake(&url, json!({"requests_per_hour_per_user": 1})).await;
    let alice = app.user("alice").await;
    let bob = app.user("bob").await;
    let (project, run_id) = run_with_log(&app, &alice, &["boom".to_string()]).await;
    app.share::<Project>(project.id, Principal::User(bob.id), Role::Viewer)
        .await;
    let uri = format!("/llm/explain/{run_id}");

    assert_eq!(app.post_raw(&alice, &uri).await.0, StatusCode::OK);
    let (status, headers, _) = app.post_raw(&alice, &uri).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let wait: u64 = headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=3600).contains(&wait));
    assert_eq!(
        received.lock().unwrap().len(),
        1,
        "the second request is not sent"
    );
    assert_eq!(
        app.post_raw(&bob, &uri).await.0,
        StatusCode::OK,
        "bob has his own count"
    );
}

/// A provider that refuses the key is a 502 whose message names no server.
#[tokio::test]
async fn explain_reports_a_provider_failure_briefly() {
    let (url, _) = fake_llm(true).await;
    let app = app_with_fake(&url, json!({})).await;
    let alice = app.user("alice").await;
    let (_, run_id) = run_with_log(&app, &alice, &["boom".to_string()]).await;
    let (status, _, body) = app
        .post_raw(&alice, &format!("/llm/explain/{run_id}"))
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let message = String::from_utf8(body).unwrap();
    assert!(message.contains("refused the API key"), "{message}");
    assert!(!message.contains("127.0.0.1"), "{message}");
}
