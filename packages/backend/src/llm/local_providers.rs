//! The providers of the desktop user: a list kept by the desktop app (settings file and keychain)
//! that the backend reads through [`LocalProviders`]. The backend does not know where the list or
//! the keys are stored; the embedding app implements the trait, the `/llm/providers` routes only
//! forward to it (like `RuntimeControl` for the container runtime).

use macworp_core::llm::{
    AddLocalProviderRequest, LocalProvidersResponse, MAX_PROVIDER_NAME_LENGTH,
};
use thiserror::Error;

use super::{Error as LlmError, Provider};

/// Why a change to the list of providers failed.
#[derive(Debug, Error, PartialEq)]
pub enum Error {
    /// The settings are unusable or the name is taken (reason), 400
    #[error("{0}")]
    Invalid(String),
    /// No provider has this name, 404
    #[error("No provider with this name")]
    NotFound,
    /// The settings file or the keychain could not be read or written (reason), 500
    #[error("The provider settings cannot be stored: {0}")]
    Storage(String),
}

/// The desktop user's providers.
///
/// The methods block (a keychain call can wait for the user), so the backend calls them from a
/// blocking task.
pub trait LocalProviders: Send + Sync {
    /// The providers with the keychain state, no keys.
    fn list(&self) -> Result<LocalProvidersResponse, Error>;

    /// Adds a provider and stores its key. Check the request with [`check_new_provider`] first.
    ///
    /// # Arguments
    /// * `request` - name, kind, model, optional URL and key
    ///
    /// # Errors
    /// [`Error::Invalid`] for unusable settings or a taken name.
    fn add(&self, request: AddLocalProviderRequest) -> Result<(), Error>;

    /// Removes a provider and its key.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    fn remove(&self, name: &str) -> Result<(), Error>;

    /// Chooses the provider requests go to.
    ///
    /// # Arguments
    /// * `name` - the provider's name, `None` turns the AI help off
    fn select(&self, name: Option<&str>) -> Result<(), Error>;

    /// The provider with this name, key included.
    ///
    /// # Arguments
    /// * `name` - the provider's name
    fn provider(&self, name: &str) -> Result<Provider, Error>;

    /// The chosen provider, key included; `None` while none is chosen.
    fn selected(&self) -> Result<Option<Provider>, Error>;
}

/// Checks a request to add a provider: the name, and the kind, model, URL and key as
/// [`Provider::new`] does. Returns the name trimmed and the provider that would be built.
///
/// # Arguments
/// * `request` - what the user entered
///
/// # Errors
/// [`Error::Invalid`] with a reason fit for the user.
pub fn check_new_provider(request: &AddLocalProviderRequest) -> Result<(String, Provider), Error> {
    let name = request.name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("The name is empty".to_string()));
    }
    if name.chars().count() > MAX_PROVIDER_NAME_LENGTH {
        return Err(Error::Invalid(format!(
            "The name is longer than {MAX_PROVIDER_NAME_LENGTH} characters"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(Error::Invalid(
            "The name must not contain control characters".to_string(),
        ));
    }
    let provider = Provider::new(
        request.kind,
        &request.model,
        request.api_key.as_deref(),
        request.base_url.as_deref(),
    )
    .map_err(|error| match error {
        LlmError::NotConfigured(reason) => Error::Invalid(reason),
        other => Error::Invalid(other.to_string()),
    })?;
    Ok((name.to_string(), provider))
}

#[cfg(test)]
mod tests {
    use macworp_core::llm::ProviderKind;

    use super::*;

    /// A request that is fine unless a test changes it.
    fn request() -> AddLocalProviderRequest {
        AddLocalProviderRequest {
            name: "  Work Claude ".to_string(),
            kind: ProviderKind::Anthropic,
            model: "claude".to_string(),
            base_url: None,
            api_key: Some("sk-ant-key".to_string()),
        }
    }

    /// A good request passes and the name is trimmed.
    #[test]
    fn good_request_passes() {
        let (name, provider) = check_new_provider(&request()).unwrap();
        assert_eq!(name, "Work Claude");
        assert_eq!(provider.kind(), ProviderKind::Anthropic);
    }

    /// Names that are empty, too long or hold control characters are refused, and so are the
    /// settings [`Provider::new`] refuses.
    #[test]
    fn bad_requests_are_refused() {
        let changes: [fn(&mut AddLocalProviderRequest); 6] = [
            |r| r.name = "  ".to_string(),
            |r| r.name = "x".repeat(MAX_PROVIDER_NAME_LENGTH + 1),
            |r| r.name = "a\nb".to_string(),
            |r| r.model = " ".to_string(),
            |r| r.api_key = None,
            |r| r.base_url = Some("http://example.org".to_string()),
        ];
        for change in changes {
            let mut bad = request();
            change(&mut bad);
            assert!(matches!(check_new_provider(&bad), Err(Error::Invalid(_))));
        }
    }

    /// The custom kinds are fine here (the desktop may use them), with and without a key.
    #[test]
    fn desktop_may_use_custom_servers() {
        let mut custom = request();
        custom.kind = ProviderKind::OpenAiCompatible;
        custom.api_key = None;
        custom.base_url = Some("http://localhost:8080/v1/".to_string());
        assert!(check_new_provider(&custom).is_ok());
        custom.base_url = None;
        assert!(check_new_provider(&custom).is_err());
    }
}
