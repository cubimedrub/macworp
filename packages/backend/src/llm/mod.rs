//! Access to large language models: hosted ones (OpenAI, Anthropic, Gemini) and self-hosted
//! OpenAI-compatible servers (llama.cpp, ollama, vLLM). The browser never talks to a provider;
//! the backend does, and shows only the reduced reasons of [`Error`]. Decisions: ADR 0010.

/// `LlmBackend`, `LlmRequest`, `LlmEvent`: the provider-independent interface
mod backend;
/// `LlmConfiguration`: the `[llm]` section of the backend configuration
mod configuration;
/// `Error`: why a request failed, reduced to safe categories
mod error;
/// `HttpLlm`: the HTTP provider layer built on `genai`
mod http;
/// `KeyCipher`: encryption of stored user keys
mod key_cipher;
/// `Provider`: one configured provider
mod provider;
/// `UserProviders`: the provider a user's requests go to (own key or the administrator's)
mod user_providers;

#[cfg(test)]
/// Tests of the HTTP layer against a local fake server
mod http_tests;

pub use backend::{LlmBackend, LlmEvent, LlmRequest};
pub use configuration::{GlobalProvider, LlmConfiguration};
pub use error::Error;
pub use http::HttpLlm;
pub use key_cipher::{KeyCipher, Sealed};
pub use provider::Provider;
pub use user_providers::{Error as UserProvidersError, UserProviders};
