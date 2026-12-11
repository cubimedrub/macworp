//! LLM providers: the kinds a user or administrator can choose, shared by backend and UI.

use serde::{Deserialize, Serialize};
use strum::{Display, EnumIter, EnumString};

/// Kind of an LLM provider: which API the backend speaks to it. The names in files and API
/// payloads are `openai`, `anthropic`, `gemini`, `mistral`, `openrouter`, `github-models`,
/// `ollama` and `openai-compatible`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Display, EnumString, EnumIter,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum ProviderKind {
    /// OpenAI (ChatGPT models) at its fixed endpoint
    #[serde(rename = "openai")]
    #[strum(serialize = "openai")]
    OpenAi,
    /// Anthropic (Claude models) at its fixed endpoint
    Anthropic,
    /// Google (Gemini models) at its fixed endpoint
    Gemini,
    /// Mistral (EU provider) at its fixed endpoint
    Mistral,
    /// OpenRouter (one key for many providers' models, named `vendor/model`) at its fixed
    /// endpoint
    #[serde(rename = "openrouter")]
    #[strum(serialize = "openrouter")]
    OpenRouter,
    /// GitHub Models (Microsoft-owned GitHub; models of several vendors behind one GitHub token
    /// with the models permission) at its fixed endpoint. This is not the Copilot subscription,
    /// which needs another login flow and is not supported.
    #[serde(rename = "github-models")]
    #[strum(serialize = "github-models")]
    GitHubModels,
    /// An Ollama server, by default `http://localhost:11434`; usually without a key. Only an
    /// administrator (global provider) or the desktop user may configure it.
    Ollama,
    /// A server that speaks the OpenAI chat-completions API (llama.cpp, vLLM, Azure OpenAI's
    /// compatible endpoint, ...) at a base URL. Only an administrator (global provider) or the
    /// desktop user may configure it.
    #[serde(rename = "openai-compatible")]
    #[strum(serialize = "openai-compatible")]
    OpenAiCompatible,
}

impl ProviderKind {
    /// Whether this kind talks to a vendor's fixed endpoint, so no URL is configured. **Only
    /// these kinds may be chosen by a web user**: the backend never fetches a URL a web user
    /// typed.
    pub fn has_fixed_endpoint(self) -> bool {
        !matches!(self, Self::Ollama | Self::OpenAiCompatible)
    }

    /// Whether a base URL has to be configured for this kind (Ollama has a default).
    pub fn requires_base_url(self) -> bool {
        matches!(self, Self::OpenAiCompatible)
    }

    /// Name of the vendor or server type for display ("Anthropic", "Ollama", ...).
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::Gemini => "Google Gemini",
            Self::Mistral => "Mistral",
            Self::OpenRouter => "OpenRouter",
            Self::GitHubModels => "GitHub Models",
            Self::Ollama => "Ollama",
            Self::OpenAiCompatible => "OpenAI-compatible server",
        }
    }

    /// Whether a key is required; servers of the other kinds may run without one.
    pub fn requires_api_key(self) -> bool {
        self.has_fixed_endpoint()
    }
}

/// Who an explanation of a failed run is written for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplainAudience {
    /// Plain words, no jargon: what happened, who can fix it and what to do next
    #[default]
    User,
    /// Technical: engine terms, the log lines that show the cause, parameters to try
    Expert,
}

impl ExplainAudience {
    /// The value of the `audience` query parameter of the explain route.
    pub fn as_query_value(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Expert => "expert",
        }
    }
}

/// Which provider a user's requests go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActiveProvider {
    /// None: the feature is off for this user
    None,
    /// The user's own key and provider
    Own,
    /// The administrator's global provider
    Global,
}

/// A provider as shown to the user, without any secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSummary {
    /// Which API it speaks
    pub kind: ProviderKind,
    /// Model name
    pub model: String,
    /// Where the text goes: the vendor's name for a hosted kind, the host of a self-hosted
    /// server. Shown before anything is sent.
    pub destination: String,
}

/// The user's own provider as stored; the key itself is never returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnProviderSummary {
    /// Which API it speaks
    pub kind: ProviderKind,
    /// Model name
    pub model: String,
    /// Address of the user's own server, empty for a hosted provider (not a secret)
    #[serde(default)]
    pub base_url: String,
    /// Last characters of the key so the user can recognise it; empty for short keys and for a
    /// server without a key
    pub key_hint: String,
    /// Where the text goes: the vendor's name for a hosted kind, the host of a self-hosted
    /// server. Empty from servers that do not send it.
    #[serde(default)]
    pub destination: String,
}

/// What the LLM help offers the signed-in user right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmStatusResponse {
    /// Which provider a request would use
    pub active: ActiveProvider,
    /// Whether the user may set up an own LLM, a key for a hosted provider or the address of an
    /// own server (Ollama, llama.cpp, another OpenAI-compatible server); the administrator
    /// allows it
    pub allow_user_llms: bool,
    /// The administrator's provider, if one is set
    pub global: Option<ProviderSummary>,
    /// The user's own stored provider, if any (it is only used while `allow_user_llms`)
    pub own: Option<OwnProviderSummary>,
}

/// Request to store the user's own provider and key (write-only: no response returns the key).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetOwnProviderRequest {
    /// Which API. A kind without a fixed endpoint (Ollama, OpenAI-compatible) is refused unless
    /// the administrator allows own servers
    pub kind: ProviderKind,
    /// Model name
    pub model: String,
    /// The API key; may be empty for an own server without authentication
    pub api_key: String,
    /// Address of the own server (`http://` or `https://`); required for the OpenAI-compatible
    /// kind, optional for Ollama, refused for a hosted kind
    #[serde(default)]
    pub base_url: String,
}

/// Debug output leaves the key out.
impl std::fmt::Debug for SetOwnProviderRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SetOwnProviderRequest")
            .field("kind", &self.kind)
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .field("api_key", &"<hidden>")
            .finish()
    }
}

/// Most characters of the name of a desktop provider.
pub const MAX_PROVIDER_NAME_LENGTH: usize = 60;

/// One provider of the desktop user's list (settings page), without its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProviderEntry {
    /// The name the user gave it; unique in the list
    pub name: String,
    /// Which API it speaks
    pub kind: ProviderKind,
    /// Model name
    pub model: String,
    /// Base URL of a self-hosted server, `None` for hosted kinds and default Ollama
    pub base_url: Option<String>,
    /// Whether a key is stored for it
    pub has_key: bool,
    /// Last characters of the key so the user can recognise it; empty without a key or for
    /// short keys
    pub key_hint: String,
    /// Whether requests go to this provider (at most one entry is selected)
    pub selected: bool,
}

/// The desktop user's providers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProvidersResponse {
    /// All providers, in the order they were added
    pub providers: Vec<LocalProviderEntry>,
    /// Whether keys are kept in the operating system's keychain; `false` means a private file in
    /// the app data directory (the keychain is not available on this machine)
    pub keychain: bool,
}

/// Request to add a provider to the desktop list. The key is write-only: no response returns it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddLocalProviderRequest {
    /// Name for the list; 1 to [`MAX_PROVIDER_NAME_LENGTH`] characters, unique
    pub name: String,
    /// Which API it speaks
    pub kind: ProviderKind,
    /// Model name
    pub model: String,
    /// Base URL; required for the OpenAI-compatible kind, optional for Ollama, refused for the
    /// hosted kinds
    #[serde(default)]
    pub base_url: Option<String>,
    /// The API key; required for the hosted kinds
    #[serde(default)]
    pub api_key: Option<String>,
}

/// Debug output leaves the key out.
impl std::fmt::Debug for AddLocalProviderRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AddLocalProviderRequest")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<hidden>"))
            .finish()
    }
}

/// Names one provider of the desktop list (remove, test connection).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProviderNameRequest {
    /// The provider's name
    pub name: String,
}

/// Chooses the provider requests go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectLocalProviderRequest {
    /// The provider's name; `None` turns the AI help off
    pub name: Option<String>,
}

/// Result of a connection test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestProviderResponse {
    /// Whether the provider answered
    pub ok: bool,
    /// What happened in a few words: the start of the answer, or the reduced reason of the
    /// failure (never a URL or a key)
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind has one readable name that serde and `Display` agree on.
    #[test]
    fn names_are_readable_and_consistent() {
        use strum::IntoEnumIterator;
        let names: Vec<String> = ProviderKind::iter().map(|kind| kind.to_string()).collect();
        assert_eq!(
            names,
            [
                "openai",
                "anthropic",
                "gemini",
                "mistral",
                "openrouter",
                "github-models",
                "ollama",
                "openai-compatible"
            ]
        );
        for kind in ProviderKind::iter() {
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{kind}\""));
            assert_eq!(serde_json::from_str::<ProviderKind>(&json).unwrap(), kind);
        }
    }

    /// The request's Debug output has no key.
    #[test]
    fn request_debug_hides_the_key() {
        let request = SetOwnProviderRequest {
            kind: ProviderKind::OpenAi,
            model: "m".to_string(),
            api_key: "sk-secret".to_string(),
            base_url: String::new(),
        };
        assert!(!format!("{request:?}").contains("sk-secret"));
    }

    /// Hosted kinds have fixed endpoints and need a key; Ollama and the compatible kind are
    /// self-hosted, and only the compatible kind needs a URL.
    #[test]
    fn endpoint_and_key_rules_per_kind() {
        for kind in [
            ProviderKind::OpenAi,
            ProviderKind::Anthropic,
            ProviderKind::Gemini,
            ProviderKind::Mistral,
            ProviderKind::OpenRouter,
            ProviderKind::GitHubModels,
        ] {
            assert!(kind.has_fixed_endpoint() && kind.requires_api_key());
        }
        assert!(!ProviderKind::Ollama.has_fixed_endpoint());
        assert!(!ProviderKind::Ollama.requires_base_url());
        assert!(ProviderKind::OpenAiCompatible.requires_base_url());
        assert!(!ProviderKind::OpenAiCompatible.requires_api_key());
    }

    /// The audience travels as a lower-case word and defaults to the plain-words one.
    #[test]
    fn audience_names() {
        assert_eq!(ExplainAudience::default(), ExplainAudience::User);
        for audience in [ExplainAudience::User, ExplainAudience::Expert] {
            assert_eq!(
                serde_json::to_string(&audience).unwrap(),
                format!("\"{}\"", audience.as_query_value())
            );
        }
    }
}
