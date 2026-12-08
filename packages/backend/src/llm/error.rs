//! Why a request to an LLM provider failed, reduced to reasons that are safe to show.
//!
//! The provider crate's own errors carry the URL, the response headers (proxy names) and the
//! body, so they are never passed on: [`Error::from_provider`] logs them at debug level and
//! keeps only a category.

use thiserror::Error;

/// Failure of a request to an LLM provider.
#[derive(Debug, Error, PartialEq)]
pub enum Error {
    /// The provider settings are unusable (reason)
    #[error("The LLM provider is not configured correctly: {0}")]
    NotConfigured(String),
    /// Nothing answered: connection refused, DNS failure, TLS failure
    #[error("The LLM provider cannot be reached")]
    Unreachable,
    /// The provider did not answer in time
    #[error("The LLM provider did not answer in time")]
    Timeout,
    /// The provider refused the key or no key was given
    #[error("The LLM provider refused the API key")]
    Unauthorized,
    /// The provider limits the request rate or the account's quota
    #[error("The LLM provider is rate limiting requests")]
    RateLimited,
    /// The provider answered with another error status (status code)
    #[error("The LLM provider answered with status {0}")]
    Rejected(u16),
    /// A stored API key cannot be decrypted: the `llm.key_secret` changed or the value was
    /// altered; the user has to enter the key again
    #[error("The stored API key cannot be read, enter it again")]
    StoredKeyUnreadable,
    /// The answer is not what an LLM provider sends
    #[error("The LLM provider sent an answer that could not be read")]
    BadResponse,
}

impl Error {
    /// Reduces an error of the provider crate to a category. The original is logged at debug
    /// level only.
    ///
    /// # Arguments
    /// * `error` - The error the provider crate returned
    pub fn from_provider(error: genai::Error) -> Self {
        tracing::debug!("LLM provider error: {error:?}");
        Self::classify(&error)
    }

    /// Picks the category of a provider crate error.
    ///
    /// # Arguments
    /// * `error` - The error to classify; wrapped errors of a stream are looked into
    fn classify(error: &genai::Error) -> Self {
        use genai::Error as E;
        match error {
            E::HttpError { status, .. } => Self::from_status(status.as_u16()),
            E::WebAdapterCall { webc_error, .. } | E::WebModelCall { webc_error, .. } => {
                Self::from_web(webc_error)
            }
            E::WebStream { error, .. } => {
                if let Some(inner) = error.downcast_ref::<genai::Error>() {
                    Self::classify(inner)
                } else if let Some(inner) = error.downcast_ref::<genai::webc::Error>() {
                    Self::from_web(inner)
                } else if let Some(inner) = error.downcast_ref::<reqwest::Error>() {
                    Self::from_reqwest(inner)
                } else {
                    Self::BadResponse
                }
            }
            E::RequiresApiKey { .. } | E::NoAuthResolver { .. } | E::NoAuthData { .. } => {
                Self::Unauthorized
            }
            E::ChatReqHasNoMessages { .. } | E::LastChatMessageIsNotUser { .. } => {
                Self::NotConfigured("the request has no user message".to_string())
            }
            _ => Self::BadResponse,
        }
    }

    /// Category of an HTTP status.
    ///
    /// # Arguments
    /// * `status` - The status code the provider answered with
    fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => Self::Unauthorized,
            429 => Self::RateLimited,
            other => Self::Rejected(other),
        }
    }

    /// Category of a web-layer error of the provider crate.
    ///
    /// # Arguments
    /// * `error` - The error of the web layer
    fn from_web(error: &genai::webc::Error) -> Self {
        if let Some(status) = error.status() {
            return Self::from_status(status.as_u16());
        }
        match error {
            genai::webc::Error::Reqwest(inner) => Self::from_reqwest(inner),
            _ => Self::BadResponse,
        }
    }

    /// Category of a transport error.
    ///
    /// # Arguments
    /// * `error` - The error of the HTTP client
    fn from_reqwest(error: &reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_connect() || error.is_request() {
            Self::Unreachable
        } else {
            Self::BadResponse
        }
    }
}
