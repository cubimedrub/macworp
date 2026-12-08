use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use macworp_core::{
    llm::{LlmStatusResponse, SetOwnProviderRequest},
    routing::LlmRouting,
};
use thiserror::Error;

use crate::{
    authentication::middleware::RequireUser,
    llm::{Error as LlmError, UserProviders, UserProvidersError},
    state::State as AppState,
};

/// Why an LLM request failed. The messages carry no key and no server detail.
#[derive(Debug, Error)]
pub enum Error {
    /// Reading or changing the user's provider failed
    #[error(transparent)]
    Providers(#[from] UserProvidersError),
}

impl IntoResponse for Error {
    fn into_response(self) -> axum::response::Response {
        let Error::Providers(error) = &self;
        let status = match error {
            UserProvidersError::NotAllowed => StatusCode::FORBIDDEN,
            UserProvidersError::NotHosted => StatusCode::BAD_REQUEST,
            UserProvidersError::Llm(LlmError::NotConfigured(_)) => StatusCode::BAD_REQUEST,
            UserProvidersError::Llm(LlmError::StoredKeyUnreadable) => StatusCode::CONFLICT,
            UserProvidersError::Llm(_) => StatusCode::BAD_GATEWAY,
            UserProvidersError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        if status.is_server_error() {
            tracing::error!("{error}");
        }
        (status, error.to_string()).into_response()
    }
}

/// The endpoints of the LLM help that every signed-in user may use: see what is on offer and
/// store or remove the own provider and key. The key is write-only: no response contains it.
pub struct LlmController;

impl LlmController {
    pub fn routes() -> Router<Arc<AppState>> {
        Router::new()
            .route(LlmRouting::STATUS_PATH, get(Self::status))
            .route(LlmRouting::SET_PATH, post(Self::set))
            .route(LlmRouting::DELETE_PATH, post(Self::remove))
    }

    /// What is on offer for the user: the provider a request would use, the global provider, the
    /// user's own one (kind, model and the last characters of the key).
    async fn status(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
    ) -> Result<Json<LlmStatusResponse>, Error> {
        let providers = UserProviders::new(state.db(), state.config().llm(), user.id);
        Ok(Json(providers.status().await?))
    }

    /// Stores the user's own provider and key (encrypted), answers with the new status.
    ///
    /// # Arguments
    /// * `request` - kind (hosted only), model and key
    async fn set(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        Json(request): Json<SetOwnProviderRequest>,
    ) -> Result<Json<LlmStatusResponse>, Error> {
        let providers = UserProviders::new(state.db(), state.config().llm(), user.id);
        providers.set(request).await?;
        Ok(Json(providers.status().await?))
    }

    /// Removes the user's own provider and key, answers with the new status.
    async fn remove(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
    ) -> Result<Json<LlmStatusResponse>, Error> {
        let providers = UserProviders::new(state.db(), state.config().llm(), user.id);
        providers.remove().await?;
        Ok(Json(providers.status().await?))
    }
}
