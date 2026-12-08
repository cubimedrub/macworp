//! Tests of [`HttpLlm`] against a local server that imitates an OpenAI-compatible API.

use axum::{
    Router,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use futures_util::StreamExt;
use macworp_core::llm::ProviderKind;
use tokio::net::TcpListener;

use super::{Error, HttpLlm, LlmBackend, LlmEvent, LlmRequest, Provider};

/// Server-sent events of a two-piece answer.
const SSE_ANSWER: &str = concat!(
    "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"}}]}\n\n",
    "data: {\"id\":\"1\",\"object\":\"chat.completion.chunk\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n",
);

/// Starts a fake server that answers chat completions, and returns its base URL. A request
/// without the bearer value `secret` gets 401.
///
/// # Arguments
/// * `status` - Status to answer with when the key is right (`200` streams an answer)
async fn serve(status: u16) -> String {
    let handler = move |headers: HeaderMap| async move {
        let authorized = headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            == Some("Bearer secret");
        if !authorized {
            return (
                StatusCode::UNAUTHORIZED,
                "{\"error\":{\"message\":\"Invalid API Key\"}}",
            )
                .into_response();
        }
        if status != 200 {
            return (StatusCode::from_u16(status).unwrap(), "{}").into_response();
        }
        ([("content-type", "text/event-stream")], SSE_ANSWER).into_response()
    };
    let application = Router::new().route("/v1/chat/completions", post(handler));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, application).await.unwrap() });
    format!("http://{address}/v1/")
}

/// A provider for the fake server.
///
/// # Arguments
/// * `base_url` - Where the fake server listens
/// * `key` - The key to send
fn provider(base_url: &str, key: Option<&str>) -> Provider {
    Provider::new(ProviderKind::OpenAiCompatible, "m", key, Some(base_url)).unwrap()
}

/// A request with a prompt only.
fn request() -> LlmRequest {
    LlmRequest {
        system: Some("Be brief.".to_string()),
        prompt: "Why?".to_string(),
    }
}

/// The answer arrives in pieces and ends with `Done`.
#[tokio::test]
async fn streams_the_answer() {
    let url = serve(200).await;
    let llm = HttpLlm::new(provider(&url, Some("secret"))).unwrap();
    let events: Vec<_> = llm.stream(request()).await.unwrap().collect().await;
    let events: Vec<LlmEvent> = events.into_iter().map(Result::unwrap).collect();
    assert_eq!(
        events,
        vec![
            LlmEvent::Text("Hel".to_string()),
            LlmEvent::Text("lo".to_string()),
            LlmEvent::Done
        ]
    );
}

/// A wrong key is reported as `Unauthorized` and the message carries no server details.
#[tokio::test]
async fn wrong_key_is_unauthorized() {
    let url = serve(200).await;
    let llm = HttpLlm::new(provider(&url, Some("wrong"))).unwrap();
    let error = llm.stream(request()).await.err().expect("must fail");
    assert_eq!(error, Error::Unauthorized);
    assert!(!error.to_string().contains("127.0.0.1"));
}

/// Rate limiting and other statuses get their own reasons.
#[tokio::test]
async fn statuses_are_categorised() {
    let limited = HttpLlm::new(provider(&serve(429).await, Some("secret"))).unwrap();
    assert_eq!(
        limited.stream(request()).await.err().expect("must fail"),
        Error::RateLimited
    );
    let broken = HttpLlm::new(provider(&serve(500).await, Some("secret"))).unwrap();
    assert_eq!(
        broken.stream(request()).await.err().expect("must fail"),
        Error::Rejected(500)
    );
}

/// Nothing listening is `Unreachable`, and the URL is not part of the message.
#[tokio::test]
async fn closed_port_is_unreachable() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let llm = HttpLlm::new(provider(&format!("http://{address}/v1/"), Some("secret"))).unwrap();
    let error = llm.stream(request()).await.err().expect("must fail");
    assert_eq!(error, Error::Unreachable);
    assert!(!error.to_string().contains(&address.to_string()));
}

/// A hosted kind sends the provider's own key (not one from the environment) and speaks the
/// vendor's API; a fake OpenAI-style server stands in for the vendor.
#[tokio::test]
async fn hosted_kind_sends_its_key() {
    let url = serve(200).await;
    let provider = Provider::new(ProviderKind::Mistral, "m", Some("secret"), None)
        .unwrap()
        .with_test_endpoint(&url);
    let llm = HttpLlm::new(provider).unwrap();
    let events: Vec<_> = llm.stream(request()).await.unwrap().collect().await;
    assert_eq!(events.len(), 3);
    let wrong = Provider::new(ProviderKind::Mistral, "m", Some("wrong"), None)
        .unwrap()
        .with_test_endpoint(&url);
    let error = HttpLlm::new(wrong).unwrap().stream(request()).await.err();
    assert_eq!(error, Some(Error::Unauthorized));
}
