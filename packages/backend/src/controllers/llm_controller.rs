use std::sync::Arc;

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::StreamExt;
use macworp_core::{
    llm::{LlmStatusResponse, SetOwnProviderRequest},
    routing::LlmRouting,
};
use sea_orm::{DbErr, EntityTrait};
use thiserror::Error;

use crate::{
    authentication::middleware::RequireUser,
    authorization::{Error as AuthorizationError, Viewer, authorize},
    llm::{
        Error as LlmError, HttpLlm, LlmBackend, LlmEvent, RunOutcome, UserProviders,
        UserProvidersError, explain_request,
    },
    models::{Project, RunLogTable, RunTable},
    state::State as AppState,
};

/// Why an LLM request failed. The messages carry no key and no server detail.
#[derive(Debug, Error)]
pub enum Error {
    /// Reading or changing the user's provider failed
    #[error(transparent)]
    Providers(#[from] UserProvidersError),
    /// The user may not see the run, or is not signed in
    #[error(transparent)]
    Authorization(#[from] AuthorizationError),
    /// The run does not exist, 404
    #[error("Run not found")]
    RunNotFound,
    /// No provider is set up for this user, 400
    #[error("The LLM help is not set up on this server")]
    NotSetUp,
    /// The user's hourly limit is used up, 429; the value is the seconds to wait
    #[error("Too many LLM requests, try again in {0} seconds")]
    RateLimited(u64),
    /// The provider failed
    #[error(transparent)]
    Llm(#[from] LlmError),
    /// The database failed, 500
    #[error("Database error: {0}")]
    Database(#[from] DbErr),
}

/// The status a failure of the provider is reported with.
///
/// # Arguments
/// * `error` - what went wrong
fn llm_status(error: &LlmError) -> StatusCode {
    match error {
        LlmError::NotConfigured(_) => StatusCode::BAD_REQUEST,
        LlmError::StoredKeyUnreadable => StatusCode::CONFLICT,
        _ => StatusCode::BAD_GATEWAY,
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match &self {
            // The authorization error knows its own status and message
            Error::Authorization(_) => {
                let Error::Authorization(error) = self else {
                    unreachable!("matched above")
                };
                return error.into_response();
            }
            Error::Providers(error) => match error {
                UserProvidersError::NotAllowed => StatusCode::FORBIDDEN,
                UserProvidersError::NotHosted => StatusCode::BAD_REQUEST,
                UserProvidersError::Llm(error) => llm_status(error),
                UserProvidersError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            },
            Error::RunNotFound => StatusCode::NOT_FOUND,
            Error::NotSetUp => StatusCode::BAD_REQUEST,
            Error::RateLimited(_) => StatusCode::TOO_MANY_REQUESTS,
            Error::Llm(error) => llm_status(error),
            Error::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        if status.is_server_error() {
            tracing::error!("{self}");
        }
        let mut response = (status, self.to_string()).into_response();
        if let Error::RateLimited(seconds) = self
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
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
            .route(LlmRouting::EXPLAIN_PATH, post(Self::explain))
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

    /// Asks the user's provider why a run failed and streams the answer as plain text.
    ///
    /// The log tail (at most `llm.max_log_bytes`) is masked before it leaves the server. Errors
    /// that happen before the first piece of the answer arrive as a status code; one that
    /// happens later ends the response early.
    ///
    /// # Arguments
    /// * `run_id` - the run to explain; the user needs the Viewer role on its project
    async fn explain(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        Path(run_id): Path<i64>,
    ) -> Result<Response, Error> {
        let user_id = user.id;
        let run = RunTable::find_by_id(run_id)
            .one(state.db())
            .await?
            .ok_or(Error::RunNotFound)?;
        authorize::<Project, Viewer>(&state, user, run.project_id).await?;

        let configuration = state.config().llm();
        let (_, provider) = UserProviders::new(state.db(), configuration, user_id)
            .resolve()
            .await?
            .ok_or(Error::NotSetUp)?;
        state
            .llm_rate_limiter()
            .check(user_id)
            .map_err(|wait| Error::RateLimited(wait.as_secs() + 1))?;

        let max_bytes = configuration.max_log_bytes();
        let (chunks, earlier_omitted) = RunLogTable::tail(state.db(), run_id, max_bytes).await?;
        let log = chunks
            .iter()
            .map(|chunk| chunk.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let outcome = RunOutcome {
            status: format!("{:?}", run.status).to_lowercase(),
            exit_code: run.exit_code,
            error: run.error,
        };
        let request = explain_request(&outcome, &log, max_bytes, earlier_omitted);

        let answer = HttpLlm::new(provider)?.stream(request).await?;
        let body = Body::from_stream(
            answer
                .take_while(|event| std::future::ready(!matches!(event, Ok(LlmEvent::Done))))
                .map(|event| match event {
                    Ok(LlmEvent::Text(text)) => Ok(Bytes::from(text)),
                    Ok(LlmEvent::Done) => Ok(Bytes::new()),
                    Err(error) => {
                        tracing::warn!("The LLM answer broke off: {error}");
                        Err(std::io::Error::other(error.to_string()))
                    }
                }),
        );
        Ok((
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            )],
            body,
        )
            .into_response())
    }
}
