//! Access to large language models: hosted ones (OpenAI, Anthropic, Gemini) and self-hosted
//! OpenAI-compatible servers (llama.cpp, ollama, vLLM). The browser never talks to a provider;
//! the backend does, and shows only the reduced reasons of [`Error`]. Decisions: ADR 0010.

/// `LlmBackend`, `LlmRequest`, `LlmEvent`: the provider-independent interface
mod backend;
/// `LlmConfiguration`: the `[llm]` section of the backend configuration
mod configuration;
/// `Error`: why a request failed, reduced to safe categories
mod error;
/// The question "why did this run fail?": prompt and log tail
mod explain;
/// `HttpLlm`: the HTTP provider layer built on `genai`
mod http;
/// `KeyCipher`: encryption of stored user keys
mod key_cipher;
#[cfg(feature = "integration")]
/// `LocalProviders`: the desktop user's providers, kept by the desktop app
mod local_providers;
/// `NetworkPolicy`: networks a user's own server must not be in
mod network_policy;
/// `Provider`: one configured provider
mod provider;
/// `RateLimiter`: requests per user and hour
mod rate_limit;
/// Masking of secrets and personal data in logs
mod redaction;
/// `UserProviders`: the provider a user's requests go to (own key or the administrator's)
mod user_providers;

#[cfg(test)]
/// Tests of the HTTP layer against a local fake server
mod http_tests;

pub use backend::{LlmBackend, LlmEvent, LlmRequest};
pub use configuration::{GlobalProvider, LlmConfiguration};
pub use error::Error;
pub use explain::{Deployment, RunOutcome, request as explain_request, tail};
pub use http::HttpLlm;
pub use key_cipher::{KeyCipher, Sealed};
#[cfg(feature = "integration")]
pub use local_providers::{Error as LocalProvidersError, LocalProviders, check_new_provider};
pub use network_policy::{DEFAULT_BLOCKED_NETWORKS, NetworkPolicy};
pub use provider::Provider;
pub use rate_limit::RateLimiter;
pub use redaction::redact;
pub use user_providers::{Error as UserProvidersError, UserProviders};
