//! The interface the rest of the backend uses to ask an LLM, independent of the provider.

use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;

use super::Error;

/// One question to an LLM.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmRequest {
    /// Instructions that frame the answer; `None` for none
    pub system: Option<String>,
    /// The user's message (for example the redacted log tail)
    pub prompt: String,
}

/// One piece of an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmEvent {
    /// More answer text
    Text(String),
    /// The answer is complete
    Done,
}

/// A way to ask an LLM; implemented by the HTTP providers (and later by an ACP agent).
pub trait LlmBackend: Send + Sync {
    /// Sends a request and streams the answer.
    ///
    /// # Arguments
    /// * `request` - The question to ask
    ///
    /// # Errors
    /// The future fails when the answer cannot be started; the stream's items fail when it breaks
    /// off. Both carry only the reduced reasons of [`Error`].
    fn stream(
        &self,
        request: LlmRequest,
    ) -> BoxFuture<'_, Result<BoxStream<'static, Result<LlmEvent, Error>>, Error>>;
}
