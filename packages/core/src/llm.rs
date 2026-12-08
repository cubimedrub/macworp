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

    /// Whether a key is required; servers of the other kinds may run without one.
    pub fn requires_api_key(self) -> bool {
        self.has_fixed_endpoint()
    }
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
}
