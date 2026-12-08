//! The `[llm]` section of the backend configuration.
//!
//! Everything is off by default: no global provider and no user keys, so nothing is sent to a
//! provider until an administrator enables one of the two (ADR 0010).

use macworp_core::llm::ProviderKind;
use serde::{Deserialize, Serialize};
use std::fmt;

use super::{Error, Provider};

/// Smallest accepted length of `key_secret` in bytes.
const MIN_KEY_SECRET_LENGTH: usize = 32;

/// Smallest accepted `max_log_bytes`: less would cut a log to nothing useful.
const MIN_LOG_BYTES: usize = 1024;

/// Default of `max_log_bytes`: 32 KiB, the tail of a log.
fn default_max_log_bytes() -> usize {
    32 * 1024
}

/// Default of `requests_per_hour_per_user`.
fn default_requests_per_hour_per_user() -> u32 {
    20
}

/// The `[llm]` table of the configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfiguration {
    /// The provider every user without an own key uses; `None` (default) means there is none.
    /// Set by the administrator, so it may be a self-hosted server (Ollama, llama.cpp, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    global_provider: Option<GlobalProvider>,
    /// Whether web users may store an API key of their own for one of the hosted providers.
    /// Off by default.
    #[serde(default)]
    allow_user_keys: bool,
    /// Secret that protects the stored user keys (they are encrypted with a key derived from
    /// it). Required (at least 32 bytes) when `allow_user_keys` is on; the generated
    /// configuration holds a random one. Different from the login `secret`; losing or changing
    /// it makes stored keys unreadable, users enter them again.
    #[serde(default)]
    key_secret: String,
    /// Most bytes of a run log (its tail) sent to a provider in one request.
    #[serde(default = "default_max_log_bytes")]
    max_log_bytes: usize,
    /// Requests one user may make per hour, `0` for no limit.
    #[serde(default = "default_requests_per_hour_per_user")]
    requests_per_hour_per_user: u32,
}

/// The administrator's provider.
#[derive(Clone, Serialize, Deserialize)]
pub struct GlobalProvider {
    /// Which API the provider speaks
    kind: ProviderKind,
    /// Model name as the provider knows it
    model: String,
    /// Base URL of a self-hosted server (Ollama default `http://localhost:11434`, required for
    /// the OpenAI-compatible kind), not allowed for hosted kinds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    /// API key written in this file; prefer `api_key_file`. Required for hosted kinds, unless
    /// `api_key_file` is set
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
    /// File holding the API key (surrounding whitespace is dropped), so the key stays out of the
    /// configuration file. Not together with `api_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key_file: Option<String>,
}

impl GlobalProvider {
    /// Builds the provider, reading the key file if one is named.
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when both key settings are given, the key file cannot be read, or
    /// the settings do not fit the kind (see [`Provider::new`]).
    pub fn provider(&self) -> Result<Provider, Error> {
        let key = match (&self.api_key, &self.api_key_file) {
            (Some(_), Some(_)) => {
                return Err(Error::NotConfigured(
                    "api_key and api_key_file are both set".to_string(),
                ));
            }
            (Some(key), None) => Some(key.clone()),
            (None, Some(path)) => Some(std::fs::read_to_string(path).map_err(|error| {
                tracing::error!("llm api_key_file `{path}` cannot be read: {error}");
                Error::NotConfigured("api_key_file cannot be read".to_string())
            })?),
            (None, None) => None,
        };
        Provider::new(
            self.kind,
            &self.model,
            key.as_deref(),
            self.base_url.as_deref(),
        )
    }
}

/// Debug output leaves the key out.
impl fmt::Debug for GlobalProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GlobalProvider")
            .field("kind", &self.kind)
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<set>"))
            .field("api_key_file", &self.api_key_file)
            .finish()
    }
}

/// Everything off, no secret: what a configuration file without an `[llm]` table means.
impl Default for LlmConfiguration {
    fn default() -> Self {
        Self {
            global_provider: None,
            allow_user_keys: false,
            key_secret: String::new(),
            max_log_bytes: default_max_log_bytes(),
            requests_per_hour_per_user: default_requests_per_hour_per_user(),
        }
    }
}

impl LlmConfiguration {
    /// The section for a newly generated configuration: everything off, with a random
    /// `key_secret` ready for the day `allow_user_keys` is switched on. (The plain default has no
    /// secret, so a file without the table does not get a new one at every start.)
    pub fn generated() -> Self {
        Self {
            key_secret: crate::configuration::generate_secret(),
            ..Self::default()
        }
    }

    /// Checks the settings that must not be used.
    ///
    /// # Errors
    /// [`Error::NotConfigured`] with the reason: unusable global provider, a user-key switch
    /// without a long enough secret, a log limit that is too small.
    pub fn validate(&self) -> Result<(), Error> {
        if let Some(global) = &self.global_provider {
            global.provider()?;
        }
        if self.allow_user_keys && self.key_secret.len() < MIN_KEY_SECRET_LENGTH {
            return Err(Error::NotConfigured(format!(
                "llm.key_secret must be at least {MIN_KEY_SECRET_LENGTH} bytes long when allow_user_keys is on"
            )));
        }
        if self.max_log_bytes < MIN_LOG_BYTES {
            return Err(Error::NotConfigured(format!(
                "llm.max_log_bytes must be at least {MIN_LOG_BYTES}"
            )));
        }
        Ok(())
    }

    /// The administrator's provider, `None` when there is none.
    ///
    /// # Errors
    /// The reasons of [`GlobalProvider::provider`]; [`Self::validate`] finds them at start.
    pub fn global_provider(&self) -> Result<Option<Provider>, Error> {
        self.global_provider
            .as_ref()
            .map(GlobalProvider::provider)
            .transpose()
    }

    /// Whether web users may store a key of their own.
    pub fn allow_user_keys(&self) -> bool {
        self.allow_user_keys
    }

    /// The secret that protects stored user keys.
    pub fn key_secret(&self) -> &str {
        &self.key_secret
    }

    /// Most bytes of a log's tail sent in one request.
    pub fn max_log_bytes(&self) -> usize {
        self.max_log_bytes
    }

    /// Requests per user and hour, `None` for no limit.
    pub fn requests_per_hour_per_user(&self) -> Option<u32> {
        Some(self.requests_per_hour_per_user).filter(|limit| *limit > 0)
    }

    /// Whether anything is switched on: a global provider or user keys.
    pub fn enabled(&self) -> bool {
        self.global_provider.is_some() || self.allow_user_keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses the `[llm]` table out of a configuration file excerpt.
    ///
    /// # Arguments
    /// * `text` - TOML text; the table is the whole document
    fn parse(text: &str) -> LlmConfiguration {
        toml::from_str(text).unwrap()
    }

    /// Without a table everything is off and valid.
    #[test]
    fn default_is_off_and_valid() {
        let configuration = LlmConfiguration::default();
        assert!(!configuration.enabled());
        assert!(configuration.validate().is_ok());
        assert!(configuration.global_provider().unwrap().is_none());
        assert_eq!(configuration.requests_per_hour_per_user(), Some(20));
    }

    /// A generated section has a secret of its own, the plain default none.
    #[test]
    fn only_the_generated_section_has_a_secret() {
        assert!(LlmConfiguration::default().key_secret().is_empty());
        assert!(LlmConfiguration::generated().key_secret().len() >= 32);
        assert!(!LlmConfiguration::generated().enabled());
    }

    /// A self-hosted global provider needs no key.
    #[test]
    fn global_ollama_provider() {
        let configuration = parse(
            "[global_provider]\nkind = \"ollama\"\nmodel = \"llama3.2\"\nbase_url = \"http://10.0.0.5:11434\"\n",
        );
        assert!(configuration.enabled());
        assert!(configuration.validate().is_ok());
        let provider = configuration.global_provider().unwrap().unwrap();
        assert_eq!(provider.model(), "llama3.2");
    }

    /// A hosted provider needs a key, from the file or from the key file.
    #[test]
    fn hosted_provider_needs_a_key() {
        let missing = parse("[global_provider]\nkind = \"anthropic\"\nmodel = \"m\"\n");
        assert!(missing.validate().is_err());
        let inline =
            parse("[global_provider]\nkind = \"anthropic\"\nmodel = \"m\"\napi_key = \"k\"\n");
        assert!(inline.validate().is_ok());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("key");
        std::fs::write(&path, "  from-file\n").unwrap();
        let from_file = parse(&format!(
            "[global_provider]\nkind = \"anthropic\"\nmodel = \"m\"\napi_key_file = {:?}\n",
            path.to_string_lossy()
        ));
        assert!(from_file.validate().is_ok());
        let both = parse(&format!(
            "[global_provider]\nkind = \"anthropic\"\nmodel = \"m\"\napi_key = \"k\"\napi_key_file = {:?}\n",
            path.to_string_lossy()
        ));
        assert!(both.validate().is_err());
        let unreadable = parse(
            "[global_provider]\nkind = \"anthropic\"\nmodel = \"m\"\napi_key_file = \"/nonexistent/key\"\n",
        );
        assert!(unreadable.validate().is_err());
    }

    /// User keys need a long enough secret.
    #[test]
    fn user_keys_need_a_secret() {
        assert!(parse("allow_user_keys = true\n").validate().is_err());
        assert!(
            parse("allow_user_keys = true\nkey_secret = \"short\"\n")
                .validate()
                .is_err()
        );
        let long = format!(
            "allow_user_keys = true\nkey_secret = \"{}\"\n",
            "x".repeat(32)
        );
        assert!(parse(&long).validate().is_ok());
    }

    /// Limits: a tiny log cut is refused, zero requests per hour means unlimited.
    #[test]
    fn limits() {
        assert!(parse("max_log_bytes = 10\n").validate().is_err());
        assert_eq!(
            parse("requests_per_hour_per_user = 0\n").requests_per_hour_per_user(),
            None
        );
    }

    /// The key never shows up in the Debug output.
    #[test]
    fn debug_hides_the_key() {
        let configuration =
            parse("[global_provider]\nkind = \"openai\"\nmodel = \"m\"\napi_key = \"sk-secret\"\n");
        assert!(!format!("{configuration:?}").contains("sk-secret"));
    }
}
