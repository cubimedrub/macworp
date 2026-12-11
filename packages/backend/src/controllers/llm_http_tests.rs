use std::sync::{Arc, Mutex};

use axum::{Router, extract::State, http::HeaderMap, response::IntoResponse, routing::post};
use http::{Method, StatusCode, header};
use macworp_core::{
    entities::{LogStream, Role},
    llm::{AddLocalProviderRequest, LocalProviderEntry, LocalProvidersResponse, ProviderKind},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::{
    authorization::Principal,
    configuration::Configuration,
    llm::{LlmConfiguration, LocalProviders, LocalProvidersError, Provider, UserProviders},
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
            json!({"allow_user_llms": true, "key_secret": SECRET}),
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
    assert_eq!(body["allow_user_llms"], false);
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

/// Blank settings are refused.
#[tokio::test]
async fn bad_requests_are_refused() {
    let app = app_with_user_keys().await;
    let alice = app.user("alice").await;
    for (kind, model, key) in [("openai", " ", KEY), ("openai", "m", " ")] {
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

/// An app on which users may also name their own server; `blocked` replaces the default list of
/// blocked networks.
///
/// # Arguments
/// * `blocked` - the blocked networks in CIDR notation
async fn app_with_user_endpoints(blocked: Value) -> TestApp {
    TestApp::new_with(move |configuration| {
        set_llm(
            configuration,
            json!({
                "allow_user_llms": true,
                "key_secret": SECRET,
                "blocked_networks": blocked,
            }),
        )
    })
    .await
}

/// The body that stores an own server.
///
/// # Arguments
/// * `kind` - `ollama` or `openai-compatible`
/// * `base_url` - the server's address
/// * `key` - API key, may be empty
fn own_server(kind: &str, base_url: &str, key: &str) -> Value {
    json!({"kind": kind, "model": "m", "api_key": key, "base_url": base_url})
}

/// A user may not name a server unless the administrator allows own LLMs.
#[tokio::test]
async fn own_server_needs_the_administrators_permission() {
    let app = TestApp::new().await;
    let alice = app.user("alice").await;
    for kind in ["ollama", "openai-compatible"] {
        let (status, _) = app
            .post(
                &alice,
                "/llm/provider",
                Some(own_server(kind, "http://10.0.0.5:11434", "")),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{kind}");
    }
    let (_, body) = app.get(&alice, "/llm/status").await;
    assert_eq!(body["allow_user_llms"], false);
    assert!(body["own"].is_null());
}

/// Addresses in blocked networks, credentials in the URL and a missing address are refused with
/// a readable reason; nothing is stored.
#[tokio::test]
async fn own_server_address_is_checked() {
    let app = app_with_user_endpoints(json!(["10.0.0.0/8", "127.0.0.0/8", "169.254.0.0/16"])).await;
    let alice = app.user("alice").await;
    for (url, reason) in [
        ("http://127.0.0.1:11434", "blocked"),
        ("http://localhost:11434", "blocked"),
        ("http://[::ffff:10.1.2.3]:11434", "blocked"),
        ("http://10.1.2.3:11434/v1/", "blocked"),
        ("http://169.254.169.254/latest/", "blocked"),
        ("http://user:pw@192.168.1.5/", "user name"),
        ("ftp://192.168.1.5/", "http"),
        ("", "required"),
    ] {
        let (status, body) = app
            .post(
                &alice,
                "/llm/provider",
                Some(own_server("openai-compatible", url, "")),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {body}");
        // The HTTP error body is plain text; the reason is checked on the handle
        let configuration = app.state.config().llm();
        let error = UserProviders::new(app.state.db(), configuration, alice.id)
            .set(serde_json::from_value(own_server("openai-compatible", url, "")).unwrap())
            .await
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{url}: {error}");
    }
    let (_, body) = app.get(&alice, "/llm/status").await;
    assert!(body["own"].is_null(), "nothing is stored: {body}");
    // A network outside the list is fine
    let (status, body) = app
        .post(
            &alice,
            "/llm/provider",
            Some(own_server("ollama", "http://192.168.1.5:11434", "")),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["own"]["kind"], "ollama");
    assert_eq!(body["own"]["base_url"], "http://192.168.1.5:11434");
    assert_eq!(body["own"]["destination"], "192.168.1.5");
    assert_eq!(body["own"]["key_hint"], "");
    assert_eq!(body["active"], "own");
}

/// An own server answers a failed run: its address, model and (empty) key are stored, the
/// request reaches it, and a policy that later blocks its network stops the request before it
/// is made.
#[tokio::test]
async fn own_server_explains_a_run_until_its_network_is_blocked() {
    let (url, received) = fake_llm(false).await;
    // Loopback is allowed here only because the fake server lives there
    let app = app_with_user_endpoints(json!(["10.0.0.0/8"])).await;
    let alice = app.user("alice").await;
    let (status, body) = app
        .post(
            &alice,
            "/llm/provider",
            Some(own_server("openai-compatible", &url, "")),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["own"]["destination"], "127.0.0.1");
    let (_, run_id) = run_with_log(&app, &alice, &["ERROR boom".to_string()]).await;
    let (status, _, answer) = app
        .post_raw(&alice, &format!("/llm/explain/{run_id}"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(String::from_utf8(answer).unwrap(), "Out of memory.");
    assert_eq!(received.lock().unwrap().len(), 1);

    // The administrator blocks the network afterwards: no request is made
    let stricter: LlmConfiguration = serde_json::from_value(json!({
        "allow_user_llms": true,
        "key_secret": SECRET,
        "blocked_networks": ["127.0.0.0/8"],
    }))
    .unwrap();
    let (_, provider) = UserProviders::new(app.state.db(), &stricter, alice.id)
        .resolve()
        .await
        .unwrap()
        .unwrap();
    assert!(crate::llm::HttpLlm::new(provider).is_err());
    assert_eq!(received.lock().unwrap().len(), 1);
}

/// A stored own server is ignored while the administrator does not allow own servers, and the
/// global provider takes over.
#[tokio::test]
async fn stored_own_server_is_ignored_when_not_allowed() {
    let app = app_with_user_endpoints(json!(["10.0.0.0/8"])).await;
    let alice = app.user("alice").await;
    let (status, _) = app
        .post(
            &alice,
            "/llm/provider",
            Some(own_server("ollama", "http://192.168.1.5:11434", "")),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let not_allowed: LlmConfiguration =
        serde_json::from_value(json!({"key_secret": SECRET})).unwrap();
    let providers = UserProviders::new(app.state.db(), &not_allowed, alice.id);
    assert_eq!(
        format!("{:?}", providers.status().await.unwrap().active),
        "None"
    );
    assert!(providers.resolve().await.unwrap().is_none());
}

/// The global provider is offered to everybody; an own key wins while user keys are allowed.
#[tokio::test]
async fn global_provider_and_precedence() {
    let app = TestApp::new_with(|configuration| {
        set_llm(
            configuration,
            json!({
                "allow_user_llms": true,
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
        "allow_user_llms": true,
        "key_secret": "fedcba9876543210fedcba9876543210",
        "global_provider": {"kind": "ollama", "model": "m"}
    }))
    .unwrap();
    let providers = UserProviders::new(app.state.db(), &changed, alice.id);
    let error = providers.resolve().await.expect_err("must fail");
    assert!(error.to_string().contains("enter it again"), "{error}");
    // The right secret still opens it
    let right: LlmConfiguration =
        serde_json::from_value(json!({"allow_user_llms": true, "key_secret": SECRET})).unwrap();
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

/// The `audience` query picks the instructions the provider gets, plain words by default, and an
/// unknown audience is refused before anything is sent.
#[tokio::test]
async fn explain_audience_picks_the_instructions() {
    let (url, received) = fake_llm(false).await;
    let app = app_with_fake(&url, json!({})).await;
    let alice = app.user("alice").await;
    let (_, run_id) = run_with_log(&app, &alice, &["ERROR boom".to_string()]).await;

    for (query, expected) in [
        ("", "no idea what containers"),
        ("?audience=user", "no idea what containers"),
        ("?audience=expert", "technical reader"),
    ] {
        let (status, ..) = app
            .post_raw(&alice, &format!("/llm/explain/{run_id}{query}"))
            .await;
        assert_eq!(status, StatusCode::OK, "{query}");
        let sent = received.lock().unwrap().last().unwrap().clone();
        assert!(sent.contains(expected), "{query}: {sent}");
        assert!(sent.contains("Workflow engine:"), "{query}: {sent}");
        assert!(
            sent.contains("role on the project: owner"),
            "{query}: {sent}"
        );
    }
    let before = received.lock().unwrap().len();
    let (status, ..) = app
        .post_raw(&alice, &format!("/llm/explain/{run_id}?audience=pirate"))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(received.lock().unwrap().len(), before, "nothing was sent");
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

/// An in-memory stand-in for the desktop's list of providers.
#[derive(Default)]
struct FakeProviders {
    /// The providers with their keys, in the order they were added
    entries: Mutex<Vec<AddLocalProviderRequest>>,
    /// The chosen provider's name
    selected: Mutex<Option<String>>,
}

impl LocalProviders for FakeProviders {
    fn list(&self) -> Result<LocalProvidersResponse, LocalProvidersError> {
        let selected = self.selected.lock().unwrap().clone();
        let providers = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .map(|entry| LocalProviderEntry {
                name: entry.name.clone(),
                kind: entry.kind,
                model: entry.model.clone(),
                base_url: entry.base_url.clone(),
                has_key: entry.api_key.is_some(),
                key_hint: entry
                    .api_key
                    .as_deref()
                    .map(|key| key[key.len().saturating_sub(4)..].to_string())
                    .unwrap_or_default(),
                selected: selected.as_deref() == Some(entry.name.as_str()),
            })
            .collect();
        Ok(LocalProvidersResponse {
            providers,
            keychain: true,
        })
    }

    fn add(&self, request: AddLocalProviderRequest) -> Result<(), LocalProvidersError> {
        let mut entries = self.entries.lock().unwrap();
        if entries
            .iter()
            .any(|entry| entry.name == request.name.trim())
        {
            return Err(LocalProvidersError::Invalid(
                "The name is taken".to_string(),
            ));
        }
        entries.push(AddLocalProviderRequest {
            name: request.name.trim().to_string(),
            ..request
        });
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), LocalProvidersError> {
        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|entry| entry.name != name);
        if entries.len() == before {
            return Err(LocalProvidersError::NotFound);
        }
        let mut selected = self.selected.lock().unwrap();
        if selected.as_deref() == Some(name) {
            *selected = None;
        }
        Ok(())
    }

    fn select(&self, name: Option<&str>) -> Result<(), LocalProvidersError> {
        if let Some(name) = name
            && !self
                .entries
                .lock()
                .unwrap()
                .iter()
                .any(|entry| entry.name == name)
        {
            return Err(LocalProvidersError::NotFound);
        }
        *self.selected.lock().unwrap() = name.map(str::to_string);
        Ok(())
    }

    fn provider(&self, name: &str) -> Result<Provider, LocalProvidersError> {
        let entries = self.entries.lock().unwrap();
        let entry = entries
            .iter()
            .find(|entry| entry.name == name)
            .ok_or(LocalProvidersError::NotFound)?;
        Provider::new(
            entry.kind,
            &entry.model,
            entry.api_key.as_deref(),
            entry.base_url.as_deref(),
        )
        .map_err(|error| LocalProvidersError::Invalid(error.to_string()))
    }

    fn selected(&self) -> Result<Option<Provider>, LocalProvidersError> {
        let name = self.selected.lock().unwrap().clone();
        name.map(|name| self.provider(&name)).transpose()
    }
}

/// The request body that adds a self-hosted provider.
///
/// # Arguments
/// * `name` - name in the list
/// * `base_url` - where the server listens
/// * `key` - the key the server expects
fn local(name: &str, base_url: &str, key: &str) -> Value {
    json!({
        "name": name,
        "kind": "openai-compatible",
        "model": "m",
        "base_url": base_url,
        "api_key": key,
    })
}

/// The list can be filled, chosen from and emptied; no response holds a key, and the chosen
/// provider is the user's own in the status.
#[tokio::test]
async fn local_list_add_select_remove() {
    let app = TestApp::new_with_local_providers(Arc::new(FakeProviders::default())).await;
    let alice = app.user("alice").await;

    let (status, body) = app.get(&alice, "/llm/providers").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["providers"], json!([]));
    let (_, body) = app.get(&alice, "/llm/status").await;
    assert_eq!(body["active"], "none");

    let (status, body) = app
        .post(
            &alice,
            "/llm/providers/add",
            Some(local(" llama ", "http://10.1.2.3:8080/v1/", KEY)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["providers"][0]["name"], "llama");
    assert_eq!(body["providers"][0]["has_key"], true);
    assert_eq!(body["providers"][0]["selected"], false);
    assert!(!body.to_string().contains(KEY), "{body}");

    let (status, body) = app
        .post(
            &alice,
            "/llm/providers/select",
            Some(json!({"name": "llama"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["providers"][0]["selected"], true);
    let (_, body) = app.get(&alice, "/llm/status").await;
    assert_eq!(body["active"], "own");
    assert_eq!(body["allow_user_llms"], false);
    assert_eq!(body["own"]["model"], "m");
    assert_eq!(body["own"]["destination"], "10.1.2.3");
    assert!(!body.to_string().contains(KEY), "{body}");

    let (_, body) = app
        .post(&alice, "/llm/providers/select", Some(json!({"name": null})))
        .await;
    assert_eq!(body["providers"][0]["selected"], false);
    let (status, _) = app
        .post(
            &alice,
            "/llm/providers/select",
            Some(json!({"name": "nope"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = app
        .post(
            &alice,
            "/llm/providers/remove",
            Some(json!({"name": "llama"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["providers"], json!([]));
    let (status, _) = app
        .post(
            &alice,
            "/llm/providers/remove",
            Some(json!({"name": "llama"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Unusable settings and a taken name are 400 and nothing is stored.
#[tokio::test]
async fn local_add_refuses_bad_settings() {
    let app = TestApp::new_with_local_providers(Arc::new(FakeProviders::default())).await;
    let alice = app.user("alice").await;
    for body in [
        json!({"name": "", "kind": "ollama", "model": "m"}),
        json!({"name": "x", "kind": "ollama", "model": " "}),
        json!({"name": "x", "kind": "openai", "model": "m"}),
        json!({"name": "x", "kind": "openai", "model": "m", "api_key": KEY, "base_url": "http://a.b"}),
        json!({"name": "x", "kind": "openai-compatible", "model": "m"}),
        json!({"name": "x", "kind": "ollama", "model": "m", "base_url": "ftp://a.b"}),
    ] {
        let (status, response) = app
            .post(&alice, "/llm/providers/add", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {response}");
    }
    let (_, body) = app.get(&alice, "/llm/providers").await;
    assert_eq!(body["providers"], json!([]));
    let good = json!({"name": "x", "kind": "ollama", "model": "m"});
    assert_eq!(
        app.post(&alice, "/llm/providers/add", Some(good.clone()))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.post(&alice, "/llm/providers/add", Some(good)).await.0,
        StatusCode::BAD_REQUEST,
        "the name is taken"
    );
}

/// The routes need a user, and the web backend (no list) does not have them.
#[tokio::test]
async fn local_routes_need_a_user_and_a_desktop() {
    let desktop = TestApp::new_with_local_providers(Arc::new(FakeProviders::default())).await;
    for (method, uri) in [
        (Method::GET, "/llm/providers"),
        (Method::POST, "/llm/providers/add"),
        (Method::POST, "/llm/providers/remove"),
        (Method::POST, "/llm/providers/select"),
        (Method::POST, "/llm/providers/test"),
    ] {
        let (status, _) = desktop.send(None, method.clone(), uri, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        let (status, _) = desktop
            .send_as_worker(WORKER_PASSWORD, method, uri, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let web = TestApp::new().await;
    let alice = web.user("alice").await;
    assert_eq!(
        web.get(&alice, "/llm/providers").await.0,
        StatusCode::NOT_FOUND
    );
}

/// "Test connection" reports an answer, and a failing provider as a reduced reason with no URL.
#[tokio::test]
async fn local_test_connection() {
    let (url, _) = fake_llm(false).await;
    let app = TestApp::new_with_local_providers(Arc::new(FakeProviders::default())).await;
    let alice = app.user("alice").await;
    app.post(
        &alice,
        "/llm/providers/add",
        Some(local("good", &url, "secret")),
    )
    .await;
    let (status, body) = app
        .post(&alice, "/llm/providers/test", Some(json!({"name": "good"})))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["message"], "Answered: Out of memory.");

    let (rejecting, _) = fake_llm(true).await;
    app.post(
        &alice,
        "/llm/providers/add",
        Some(local("bad", &rejecting, "wrong")),
    )
    .await;
    let (status, body) = app
        .post(&alice, "/llm/providers/test", Some(json!({"name": "bad"})))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], false);
    let message = body["message"].as_str().unwrap();
    assert!(message.contains("refused the API key"), "{message}");
    assert!(!message.contains("127.0.0.1"), "{message}");

    let (status, _) = app
        .post(&alice, "/llm/providers/test", Some(json!({"name": "nope"})))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// The explanation goes to the provider the desktop user chose, and to none while none is chosen.
#[tokio::test]
async fn explain_uses_the_chosen_local_provider() {
    let (url, received) = fake_llm(false).await;
    let app = TestApp::new_with_local_providers(Arc::new(FakeProviders::default())).await;
    let alice = app.user("alice").await;
    let (_, run_id) = run_with_log(&app, &alice, &["boom".to_string()]).await;
    let uri = format!("/llm/explain/{run_id}");

    assert_eq!(app.post_raw(&alice, &uri).await.0, StatusCode::BAD_REQUEST);
    app.post(
        &alice,
        "/llm/providers/add",
        Some(local("llama", &url, "secret")),
    )
    .await;
    assert_eq!(app.post_raw(&alice, &uri).await.0, StatusCode::BAD_REQUEST);
    app.post(
        &alice,
        "/llm/providers/select",
        Some(json!({"name": "llama"})),
    )
    .await;
    let (status, _, body) = app.post_raw(&alice, &uri).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(String::from_utf8(body).unwrap(), "Out of memory.");
    assert_eq!(received.lock().unwrap().len(), 1);
}
