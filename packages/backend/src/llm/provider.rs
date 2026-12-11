//! One configured LLM provider: kind, model, optional key and, for the custom kind, a URL.

use macworp_core::llm::ProviderKind;
use std::fmt;

use super::{Error, NetworkPolicy};

/// Everything needed to talk to one LLM provider.
#[derive(Clone, PartialEq)]
pub struct Provider {
    /// Which API the provider speaks
    kind: ProviderKind,
    /// Model name as the provider knows it
    model: String,
    /// API key; `None` for a server without authentication (the custom kind)
    api_key: Option<String>,
    /// Base URL of the server, only for [`ProviderKind::OpenAiCompatible`]
    base_url: Option<String>,
    /// Networks this provider's server must not be in: set for an address a web user typed,
    /// `None` for the administrator's provider and the desktop user's list (trusted)
    restriction: Option<NetworkPolicy>,
}

impl Provider {
    /// Builds a provider and checks that its parts fit its kind.
    ///
    /// # Arguments
    /// * `kind` - Which API the provider speaks
    /// * `model` - Model name; must not be blank
    /// * `api_key` - API key; required for the hosted kinds, optional for Ollama and the
    ///   compatible kind; a blank key counts as none
    /// * `base_url` - Base URL (`http://` or `https://`); required for the compatible kind,
    ///   optional for Ollama (default `http://localhost:11434`) and refused for the hosted kinds
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when a part is missing, blank or does not fit the kind.
    pub fn new(
        kind: ProviderKind,
        model: &str,
        api_key: Option<&str>,
        base_url: Option<&str>,
    ) -> Result<Self, Error> {
        let model = model.trim();
        if model.is_empty() {
            return Err(Error::NotConfigured("the model name is empty".to_string()));
        }
        let api_key = api_key.map(str::trim).filter(|key| !key.is_empty());
        if kind.requires_api_key() && api_key.is_none() {
            return Err(Error::NotConfigured(format!("{kind} needs an API key")));
        }
        let base_url = base_url.map(str::trim).filter(|url| !url.is_empty());
        let base_url = match (
            kind.has_fixed_endpoint(),
            kind.requires_base_url(),
            base_url,
        ) {
            (true, _, Some(_)) => {
                return Err(Error::NotConfigured(format!("{kind} has a fixed endpoint")));
            }
            (false, true, None) => {
                return Err(Error::NotConfigured(format!("{kind} needs a base URL")));
            }
            (false, _, Some(url)) => {
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return Err(Error::NotConfigured(
                        "the base URL must start with http:// or https://".to_string(),
                    ));
                }
                Some(url.to_string())
            }
            (_, _, None) => None,
        };
        Ok(Self {
            kind,
            model: model.to_string(),
            api_key: api_key.map(str::to_string),
            base_url,
            restriction: None,
        })
    }

    /// Marks the provider's server address as user supplied: requests only go to addresses
    /// outside the blocked networks.
    ///
    /// # Arguments
    /// * `policy` - the networks that must not be reached
    pub fn restricted(mut self, policy: NetworkPolicy) -> Self {
        self.restriction = Some(policy);
        self
    }

    /// The network restriction of a user supplied address, if any.
    pub(super) fn restriction(&self) -> Option<&NetworkPolicy> {
        self.restriction.as_ref()
    }

    /// Which API the provider speaks.
    pub fn kind(&self) -> ProviderKind {
        self.kind
    }

    /// Model name as the provider knows it.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Points a hosted provider at a local test server instead of the vendor.
    ///
    /// # Arguments
    /// * `base_url` - Where the test server listens
    #[cfg(test)]
    pub(super) fn with_test_endpoint(mut self, base_url: &str) -> Self {
        self.base_url = Some(base_url.to_string());
        self
    }

    /// The API key, if any. Never log or serialize it.
    pub(super) fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    /// Where requests go, for display before anything is sent: the vendor's name for a hosted
    /// kind, the host of the base URL for a self-hosted server (Ollama without a URL:
    /// `localhost`).
    pub fn destination(&self) -> String {
        match self.base_url() {
            Some(url) => reqwest::Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
                .unwrap_or_else(|| self.kind.label().to_string()),
            None if self.kind == ProviderKind::Ollama => "localhost".to_string(),
            None => self.kind.label().to_string(),
        }
    }

    /// The base URL of a self-hosted server.
    pub(super) fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }
}

/// Debug output leaves the key out, so a provider can be logged safely.
impl fmt::Debug for Provider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Provider")
            .field("kind", &self.kind)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "<set>"))
            .field("base_url", &self.base_url)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hosted kind needs a key and refuses a URL.
    #[test]
    fn hosted_kinds_need_a_key_and_no_url() {
        assert!(Provider::new(ProviderKind::Anthropic, "m", None, None).is_err());
        assert!(Provider::new(ProviderKind::Anthropic, "m", Some("  "), None).is_err());
        assert!(Provider::new(ProviderKind::Gemini, "m", Some("k"), Some("http://x/")).is_err());
        assert!(Provider::new(ProviderKind::OpenAi, "m", Some("k"), None).is_ok());
        assert!(Provider::new(ProviderKind::Mistral, "m", Some("k"), None).is_ok());
        assert!(Provider::new(ProviderKind::GitHubModels, "m", Some("k"), None).is_ok());
        assert!(Provider::new(ProviderKind::GitHubModels, "m", None, None).is_err());
        assert!(Provider::new(ProviderKind::OpenRouter, "a/b", None, None).is_err());
    }

    /// Ollama needs neither a key nor a URL (default localhost); a URL must be http(s).
    #[test]
    fn ollama_needs_nothing() {
        assert!(Provider::new(ProviderKind::Ollama, "m", None, None).is_ok());
        assert!(Provider::new(ProviderKind::Ollama, "m", None, Some("http://h:11434")).is_ok());
        assert!(Provider::new(ProviderKind::Ollama, "m", None, Some("h:11434")).is_err());
    }

    /// The custom kind needs an http(s) URL, the key is optional.
    #[test]
    fn custom_kind_needs_an_http_url() {
        let kind = ProviderKind::OpenAiCompatible;
        assert!(Provider::new(kind, "m", None, None).is_err());
        assert!(Provider::new(kind, "m", None, Some("ftp://x")).is_err());
        assert!(Provider::new(kind, "m", None, Some("http://127.0.0.1:8080/v1/")).is_ok());
    }

    /// A blank model is refused.
    #[test]
    fn blank_model_is_refused() {
        assert!(Provider::new(ProviderKind::OpenAi, " ", Some("k"), None).is_err());
    }

    /// The key does not show up in the Debug output.
    #[test]
    fn debug_hides_the_key() {
        let provider = Provider::new(ProviderKind::OpenAi, "m", Some("sk-secret"), None).unwrap();
        assert!(!format!("{provider:?}").contains("sk-secret"));
    }
}
