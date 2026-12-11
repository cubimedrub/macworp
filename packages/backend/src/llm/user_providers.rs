//! The provider a user's requests go to: their own stored key, or the administrator's provider.
//!
//! Order (ADR 0010): the user's own provider while the administrator allows it (`llm.allow_user_llms`),
//! otherwise the global
//! provider, otherwise none. A stored own provider stays in the database when the administrator
//! switches that off, but is not used. An own server's address is checked against
//! `llm.blocked_networks` when it is saved and on every request ([`super::NetworkPolicy`]).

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
    /// The administrator does not allow own LLMs, 403
    #[error("Own LLMs are not allowed on this server")]
    NotAllowed,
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
        let own_usable = own
            .as_ref()
            .is_some_and(|row| ProviderKind::from_str(&row.kind).is_ok())
            && self.configuration.allow_user_llms();
        let active = if own_usable {
            ActiveProvider::Own
        } else if global.is_some() {
            ActiveProvider::Global
        } else {
            ActiveProvider::None
        };
        let own = own.and_then(|row| {
            let kind = ProviderKind::from_str(&row.kind).ok()?;
            // Where the text goes: the vendor, or the host of the user's own server
            let destination = if kind.has_fixed_endpoint() {
                kind.label().to_string()
            } else {
                Provider::new(kind, &row.model, None, Some(&row.base_url))
                    .map(|provider| provider.destination())
                    .unwrap_or_else(|_| kind.label().to_string())
            };
            Some(OwnProviderSummary {
                kind,
                model: row.model,
                base_url: row.base_url,
                key_hint: row.key_hint,
                destination,
            })
        });
        Ok(LlmStatusResponse {
            active,
            allow_user_llms: self.configuration.allow_user_llms(),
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
        if let Some(row) = StoredProvider::of_user(self.db, self.user_id).await? {
            let kind =
                ProviderKind::from_str(&row.kind).map_err(|_| LlmError::StoredKeyUnreadable)?;
            if self.configuration.allow_user_llms() {
                let cipher = KeyCipher::new(self.configuration.key_secret())?;
                let key = cipher.open(
                    self.user_id,
                    &row.kind,
                    &Sealed {
                        nonce: row.nonce,
                        ciphertext: row.ciphertext,
                    },
                )?;
                let base_url = Some(row.base_url.as_str()).filter(|url| !url.is_empty());
                let mut provider = Provider::new(kind, &row.model, Some(&key), base_url)?;
                if !kind.has_fixed_endpoint() {
                    // The address was typed by a user: the blocked networks apply
                    provider = provider.restricted(self.configuration.network_policy()?);
                }
                return Ok(Some((ActiveProvider::Own, provider)));
            }
        }
        Ok(self
            .global()
            .map(|provider| (ActiveProvider::Global, provider)))
    }

    /// Stores the user's own provider and key, encrypted, replacing a previous one.
    ///
    /// # Arguments
    /// * `request` - kind, model, key and, for an own server, its address
    ///
    /// # Errors
    /// [`Error::NotAllowed`] unless the administrator allows own LLMs,
    /// [`LlmError::NotConfigured`] (wrapped) for a blank model or key, a missing or unusable
    /// address, or an address in a blocked network.
    pub async fn set(&self, request: SetOwnProviderRequest) -> Result<(), Error> {
        let hosted = request.kind.has_fixed_endpoint();
        if !self.configuration.allow_user_llms() {
            return Err(Error::NotAllowed);
        }
        let key = request.api_key.trim();
        let base_url = request.base_url.trim();
        let provider = if hosted {
            // Validates kind, model and key the same way a request will later
            Provider::new(request.kind, &request.model, Some(key), None)?
        } else {
            if base_url.is_empty() {
                return Err(LlmError::NotConfigured("the base URL is required".to_string()).into());
            }
            self.configuration
                .network_policy()?
                .verify(base_url)
                .await?;
            Provider::new(request.kind, &request.model, Some(key), Some(base_url))?
        };
        let cipher = KeyCipher::new(self.configuration.key_secret())?;
        let kind = request.kind.to_string();
        let sealed = cipher.seal(self.user_id, &kind, key)?;
        StoredProvider::replace(
            self.db,
            StoredProvider {
                user_id: self.user_id,
                kind,
                model: provider.model().to_string(),
                base_url: base_url.to_string(),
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
