use http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::{
    configuration::Configuration,
    llm::{LlmConfiguration, UserProviders},
    models::llm_user_provider::Model as StoredProvider,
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
