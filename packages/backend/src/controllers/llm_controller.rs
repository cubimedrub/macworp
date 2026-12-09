use std::sync::Arc;

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::StreamExt;
#[cfg(feature = "integration")]
use macworp_core::llm::{
    ActiveProvider, AddLocalProviderRequest, LocalProviderNameRequest, LocalProvidersResponse,
    OwnProviderSummary, SelectLocalProviderRequest, TestProviderResponse,
};
use macworp_core::{
    llm::{ExplainAudience, LlmStatusResponse, SetOwnProviderRequest},
    routing::LlmRouting,
};
use sea_orm::{DbErr, EntityTrait};
use thiserror::Error;

use crate::{
    authentication::middleware::RequireUser,
    authorization::{Error as AuthorizationError, Viewer, authorize},
    llm::{
        Deployment, Error as LlmError, HttpLlm, LlmBackend, LlmEvent, LlmRequest, Provider,
        RunOutcome, UserProviders, UserProvidersError, explain_request,
    },
    models::{Project, RunLogTable, RunTable},
    state::State as AppState,
};

/// The query of the explain route.
#[derive(Debug, serde::Deserialize)]
struct ExplainQuery {
    /// Who the answer is for, plain words when absent
    #[serde(default)]
    audience: ExplainAudience,
}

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
    /// The desktop user's list of providers failed or refused a change
    #[cfg(feature = "integration")]
    #[error(transparent)]
    Local(#[from] crate::llm::LocalProvidersError),
    /// The routes of the desktop list on a backend that has none, 404
    #[cfg(feature = "integration")]
    #[error("Not available on this server")]
    NoLocalProviders,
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
            #[cfg(feature = "integration")]
            Error::Local(error) => match error {
                crate::llm::LocalProvidersError::Invalid(_) => StatusCode::BAD_REQUEST,
                crate::llm::LocalProvidersError::NotFound => StatusCode::NOT_FOUND,
                crate::llm::LocalProvidersError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
            },
            #[cfg(feature = "integration")]
            Error::NoLocalProviders => StatusCode::NOT_FOUND,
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
        let router = Router::new()
            .route(LlmRouting::STATUS_PATH, get(Self::status))
            .route(LlmRouting::SET_PATH, post(Self::set))
            .route(LlmRouting::DELETE_PATH, post(Self::remove))
            .route(LlmRouting::EXPLAIN_PATH, post(Self::explain));
        #[cfg(feature = "integration")]
        let router = router
            .route(LlmRouting::LOCAL_LIST_PATH, get(Self::local_list))
            .route(LlmRouting::LOCAL_ADD_PATH, post(Self::local_add))
            .route(LlmRouting::LOCAL_REMOVE_PATH, post(Self::local_remove))
            .route(LlmRouting::LOCAL_SELECT_PATH, post(Self::local_select))
            .route(LlmRouting::LOCAL_TEST_PATH, post(Self::local_test));
        router
    }

    /// What is on offer for the user: the provider a request would use, the global provider, the
    /// user's own one (kind, model and the last characters of the key).
    async fn status(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
    ) -> Result<Json<LlmStatusResponse>, Error> {
        #[cfg(feature = "integration")]
        if let Some(local) = state.local_providers() {
            return Ok(Json(Self::local_status(local.clone()).await?));
        }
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
    /// * `query` - the `audience` the answer is written for, plain words by default
    async fn explain(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        Path(run_id): Path<i64>,
        Query(query): Query<ExplainQuery>,
    ) -> Result<Response, Error> {
        let user_id = user.id;
        let is_admin = user.is_admin;
        let run = RunTable::find_by_id(run_id)
            .one(state.db())
            .await?
            .ok_or(Error::RunNotFound)?;
        let role = authorize::<Project, Viewer>(&state, user, run.project_id)
            .await?
            .role;

        let configuration = state.config().llm();
        let provider = Self::provider_of(&state, user_id)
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
            failure_reason: run.failure_reason,
            engine: format!("{:?}", run.configuration.engine()),
            engine_version: run.configuration.engine_version().map(str::to_string),
            role,
            deployment: if Self::is_desktop(&state) {
                Deployment::desktop_here()
            } else {
                Deployment::Server
            },
            container_runtime: run.container_runtime,
            is_admin,
        };
        let request = explain_request(&outcome, &log, max_bytes, earlier_omitted, query.audience);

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

    /// Whether the backend runs inside the desktop app (it has a list of local providers).
    ///
    /// # Arguments
    /// * `state` - the application state
    fn is_desktop(state: &AppState) -> bool {
        #[cfg(feature = "integration")]
        return state.local_providers().is_some();
        #[cfg(not(feature = "integration"))]
        {
            let _ = state;
            false
        }
    }

    /// The provider a request of the user goes to: the desktop user's chosen one, else the
    /// own or global provider of the configuration. `None` when the help is off for them.
    ///
    /// # Arguments
    /// * `state` - the application state
    /// * `user_id` - the user asking
    async fn provider_of(state: &AppState, user_id: i64) -> Result<Option<Provider>, Error> {
        #[cfg(feature = "integration")]
        if let Some(local) = state.local_providers() {
            let local = local.clone();
            return Self::blocking(move || local.selected()).await;
        }
        Ok(
            UserProviders::new(state.db(), state.config().llm(), user_id)
                .resolve()
                .await?
                .map(|(_, provider)| provider),
        )
    }
}

/// The routes of the desktop user's list of providers.
#[cfg(feature = "integration")]
impl LlmController {
    /// Runs a call of the list on a blocking thread: the list reads files and the keychain.
    ///
    /// # Arguments
    /// * `work` - the call
    async fn blocking<T: Send + 'static>(
        work: impl FnOnce() -> Result<T, crate::llm::LocalProvidersError> + Send + 'static,
    ) -> Result<T, Error> {
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|error| {
                crate::llm::LocalProvidersError::Storage(format!("the task failed: {error}"))
            })?
            .map_err(Error::Local)
    }

    /// The list of the desktop, or 404 on a backend that has none.
    ///
    /// # Arguments
    /// * `state` - the application state
    fn local(state: &AppState) -> Result<Arc<dyn crate::llm::LocalProviders>, Error> {
        state
            .local_providers()
            .cloned()
            .ok_or(Error::NoLocalProviders)
    }

    /// What the desktop user's choice means as a status: the chosen provider counts as the
    /// user's own, there is no global one and no key form on the page of a run.
    ///
    /// # Arguments
    /// * `local` - the desktop's list
    async fn local_status(
        local: Arc<dyn crate::llm::LocalProviders>,
    ) -> Result<LlmStatusResponse, Error> {
        let (list, selected) =
            Self::blocking(move || Ok((local.list()?, local.selected()?))).await?;
        let own = selected.and_then(|provider| {
            let entry = list.providers.iter().find(|entry| entry.selected)?;
            Some(OwnProviderSummary {
                kind: provider.kind(),
                model: provider.model().to_string(),
                key_hint: entry.key_hint.clone(),
                destination: provider.destination(),
            })
        });
        Ok(LlmStatusResponse {
            active: if own.is_some() {
                ActiveProvider::Own
            } else {
                ActiveProvider::None
            },
            allow_user_keys: false,
            global: None,
            own,
        })
    }

    /// The desktop user's providers.
    async fn local_list(
        State(state): State<Arc<AppState>>,
        RequireUser(_user): RequireUser,
    ) -> Result<Json<LocalProvidersResponse>, Error> {
        let local = Self::local(&state)?;
        Ok(Json(Self::blocking(move || local.list()).await?))
    }

    /// Adds a provider and stores its key, answers with the new list.
    ///
    /// # Arguments
    /// * `request` - name, kind, model, optional URL and key
    async fn local_add(
        State(state): State<Arc<AppState>>,
        RequireUser(_user): RequireUser,
        Json(request): Json<AddLocalProviderRequest>,
    ) -> Result<Json<LocalProvidersResponse>, Error> {
        let local = Self::local(&state)?;
        crate::llm::check_new_provider(&request)?;
        Ok(Json(
            Self::blocking(move || {
                local.add(request)?;
                local.list()
            })
            .await?,
        ))
    }

    /// Removes a provider and its key, answers with the new list.
    ///
    /// # Arguments
    /// * `request` - the provider's name
    async fn local_remove(
        State(state): State<Arc<AppState>>,
        RequireUser(_user): RequireUser,
        Json(request): Json<LocalProviderNameRequest>,
    ) -> Result<Json<LocalProvidersResponse>, Error> {
        let local = Self::local(&state)?;
        Ok(Json(
            Self::blocking(move || {
                local.remove(&request.name)?;
                local.list()
            })
            .await?,
        ))
    }

    /// Chooses the provider requests go to, answers with the new list.
    ///
    /// # Arguments
    /// * `request` - the provider's name, `None` turns the AI help off
    async fn local_select(
        State(state): State<Arc<AppState>>,
        RequireUser(_user): RequireUser,
        Json(request): Json<SelectLocalProviderRequest>,
    ) -> Result<Json<LocalProvidersResponse>, Error> {
        let local = Self::local(&state)?;
        Ok(Json(
            Self::blocking(move || {
                local.select(request.name.as_deref())?;
                local.list()
            })
            .await?,
        ))
    }

    /// Sends a one-word prompt to a provider and reports whether it answered. A failure of the
    /// provider is an answer (`ok: false` with the reduced reason), not an error status.
    ///
    /// # Arguments
    /// * `request` - the provider's name
    async fn local_test(
        State(state): State<Arc<AppState>>,
        RequireUser(_user): RequireUser,
        Json(request): Json<LocalProviderNameRequest>,
    ) -> Result<Json<TestProviderResponse>, Error> {
        /// Longest wait for the test: a self-hosted model may need a while to load.
        const TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
        /// Most characters of the answer shown.
        const MAX_ANSWER_CHARACTERS: usize = 80;

        let local = Self::local(&state)?;
        let provider = Self::blocking(move || local.provider(&request.name)).await?;
        let llm = HttpLlm::new(provider)?;
        let prompt = LlmRequest {
            system: None,
            prompt: "Reply with the single word: ok".to_string(),
        };
        let attempt = async {
            let mut answer = String::new();
            let mut stream = llm.stream(prompt).await?;
            while let Some(event) = stream.next().await {
                match event? {
                    LlmEvent::Text(text) => answer.push_str(&text),
                    LlmEvent::Done => break,
                }
            }
            Ok::<_, LlmError>(answer)
        };
        let result = match tokio::time::timeout(TEST_TIMEOUT, attempt).await {
            Ok(result) => result,
            Err(_) => Err(LlmError::Timeout),
        };
        Ok(Json(match result {
            Ok(answer) => TestProviderResponse {
                ok: true,
                message: format!(
                    "Answered: {}",
                    answer
                        .trim()
                        .chars()
                        .take(MAX_ANSWER_CHARACTERS)
                        .collect::<String>()
                ),
            },
            Err(error) => TestProviderResponse {
                ok: false,
                message: error.to_string(),
            },
        }))
    }
}
