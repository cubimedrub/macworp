//! The provider a user's requests go to: their own stored key, or the administrator's provider.
//!
//! Order (ADR 0010): the user's own provider while `llm.allow_user_keys` is on, otherwise the
//! global provider, otherwise none. A stored own provider stays in the database when the
//! administrator switches user keys off, but is not used.

use macworp_core::llm::{
    ActiveProvider, LlmStatusResponse, OwnProviderSummary, ProviderKind, ProviderSummary,
    SetOwnProviderRequest,
};
use sea_orm::{DatabaseConnection, DbErr};
use std::str::FromStr;
use thiserror::Error;

use super::{Error as LlmError, KeyCipher, LlmConfiguration, Provider, Sealed};
use crate::models::llm_user_provider::Model as StoredProvider;

/// Why a user's provider could not be read or changed.
#[derive(Debug, Error)]
pub enum Error {
    /// The database failed, 500
    #[error("Database error: {0}")]
    Database(#[from] DbErr),
    /// The administrator does not allow user keys, 403
    #[error("Own API keys are not allowed on this server")]
    NotAllowed,
    /// The kind has no fixed endpoint (Ollama, OpenAI-compatible): a web user may not name a
    /// server, 400
    #[error("This provider kind cannot be chosen: only hosted providers are allowed")]
    NotHosted,
    /// The settings are unusable or the stored key cannot be read
    #[error(transparent)]
    Llm(#[from] LlmError),
}

/// The provider settings of one user: what they stored and what applies to them.
pub struct UserProviders<'a> {
    /// Database connection
    db: &'a DatabaseConnection,
    /// The `[llm]` section of the configuration
    configuration: &'a LlmConfiguration,
    /// The user
    user_id: i64,
}

impl<'a> UserProviders<'a> {
    /// Creates the handle.
    ///
    /// # Arguments
    /// * `db` - database connection
    /// * `configuration` - the `[llm]` section of the configuration
    /// * `user_id` - the user
    pub fn new(
        db: &'a DatabaseConnection,
        configuration: &'a LlmConfiguration,
        user_id: i64,
    ) -> Self {
        Self {
            db,
            configuration,
            user_id,
        }
    }

    /// The administrator's provider; an unusable one (key file gone) counts as none and is
    /// logged, the configuration check found it at start.
    fn global(&self) -> Option<Provider> {
        match self.configuration.global_provider() {
            Ok(provider) => provider,
            Err(error) => {
                tracing::error!("the global LLM provider is unusable: {error}");
                None
            }
        }
    }

    /// What is on offer for the user, without any secret.
    pub async fn status(&self) -> Result<LlmStatusResponse, Error> {
        let own = StoredProvider::of_user(self.db, self.user_id).await?;
        let global = self.global();
        let own_usable = self.configuration.allow_user_keys() && own.is_some();
        let active = if own_usable {
            ActiveProvider::Own
        } else if global.is_some() {
            ActiveProvider::Global
        } else {
            ActiveProvider::None
        };
        let own = own.and_then(|row| {
            let kind = ProviderKind::from_str(&row.kind).ok()?;
            Some(OwnProviderSummary {
                kind,
                model: row.model,
                key_hint: row.key_hint,
                // Hosted kinds only: the vendor is where the text goes
                destination: kind.label().to_string(),
            })
        });
        Ok(LlmStatusResponse {
            active,
            allow_user_keys: self.configuration.allow_user_keys(),
            global: global.map(|provider| ProviderSummary {
                kind: provider.kind(),
                model: provider.model().to_string(),
                destination: provider.destination(),
            }),
            own,
        })
    }

    /// The provider a request of this user goes to, `None` when the help is off for them.
    ///
    /// # Errors
    /// [`LlmError::StoredKeyUnreadable`] (wrapped) when the own key cannot be decrypted, so the
    /// request is refused instead of silently using the global provider (which would send the
    /// user's text somewhere they did not choose).
    pub async fn resolve(&self) -> Result<Option<(ActiveProvider, Provider)>, Error> {
        if self.configuration.allow_user_keys()
            && let Some(row) = StoredProvider::of_user(self.db, self.user_id).await?
        {
            let kind =
                ProviderKind::from_str(&row.kind).map_err(|_| LlmError::StoredKeyUnreadable)?;
            let cipher = KeyCipher::new(self.configuration.key_secret())?;
            let key = cipher.open(
                self.user_id,
                &row.kind,
                &Sealed {
                    nonce: row.nonce,
                    ciphertext: row.ciphertext,
                },
            )?;
            let provider = Provider::new(kind, &row.model, Some(&key), None)?;
            return Ok(Some((ActiveProvider::Own, provider)));
        }
        Ok(self
            .global()
            .map(|provider| (ActiveProvider::Global, provider)))
    }

    /// Stores the user's own provider and key, encrypted, replacing a previous one.
    ///
    /// # Arguments
    /// * `request` - kind, model and key; the kind must be a hosted one
    ///
    /// # Errors
    /// [`Error::NotAllowed`] unless the administrator allows user keys, [`Error::NotHosted`] for
    /// a kind without a fixed endpoint, [`LlmError::NotConfigured`] (wrapped) for a blank model
    /// or key.
    pub async fn set(&self, request: SetOwnProviderRequest) -> Result<(), Error> {
        if !self.configuration.allow_user_keys() {
            return Err(Error::NotAllowed);
        }
        if !request.kind.has_fixed_endpoint() {
            return Err(Error::NotHosted);
        }
        // Validates kind, model and key the same way a request will later
        let provider = Provider::new(request.kind, &request.model, Some(&request.api_key), None)?;
        let key = request.api_key.trim();
        let cipher = KeyCipher::new(self.configuration.key_secret())?;
        let kind = request.kind.to_string();
        let sealed = cipher.seal(self.user_id, &kind, key)?;
        StoredProvider::replace(
            self.db,
            StoredProvider {
                user_id: self.user_id,
                kind,
                model: provider.model().to_string(),
                nonce: sealed.nonce,
                ciphertext: sealed.ciphertext,
                key_hint: Self::hint(key),
                updated_at: chrono::Utc::now(),
            },
        )
        .await?;
        Ok(())
    }

    /// Removes the user's own provider and key.
    pub async fn remove(&self) -> Result<(), Error> {
        StoredProvider::remove(self.db, self.user_id).await?;
        Ok(())
    }

    /// The last four characters of a key, empty for a key shorter than twelve characters (a
    /// hint of a short key would give too much away).
    ///
    /// # Arguments
    /// * `key` - the API key
    pub fn hint(key: &str) -> String {
        let characters: Vec<char> = key.chars().collect();
        if characters.len() < 12 {
            return String::new();
        }
        characters[characters.len() - 4..].iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Short keys show no hint, long ones their last four characters.
    #[test]
    fn hint_of_keys() {
        assert_eq!(UserProviders::hint("short"), "");
        assert_eq!(UserProviders::hint("sk-abcdefghijklmnop1234"), "1234");
    }
}
