use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use macworp_core::{
    hub::{HubEntryResponse, HubIndexResponse},
    responses::ImportedWorkflowResponse,
    routing::HubRouting,
};
use thiserror::Error;

use super::workflow_integrations_controllers::{
    Error as WorkflowError, WorkflowIntegrationsController, check_description_length,
};
use crate::{authentication::middleware::RequireUser, hub::HubClient, state::State as AppState};

/// Why a hub request failed.
#[derive(Debug, Error)]
pub enum Error {
    /// The administrator turned the hub off (`hub_url` is empty), 423 so clients can tell it
    /// from an unknown entry (404)
    #[error("The workflow hub is not enabled on this server")]
    Disabled,
    /// The hub could not be read or the entry is not acceptable, see [`crate::hub::Error`]
    #[error(transparent)]
    Hub(#[from] crate::hub::Error),
    /// Creating the workflow failed
    #[error(transparent)]
    Workflow(#[from] WorkflowError),
}

impl IntoResponse for Error {
    fn into_response(self) -> axum::response::Response {
        use crate::hub::Error as HubError;
        let status = match &self {
            Error::Workflow(_) => None,
            Error::Disabled => Some(StatusCode::LOCKED),
            Error::Hub(HubError::NotFound(_)) => Some(StatusCode::NOT_FOUND),
            Error::Hub(HubError::Unavailable(_)) => Some(StatusCode::SERVICE_UNAVAILABLE),
            // The hub answered with a file that must not be used
            Error::Hub(HubError::Rejected { .. }) => Some(StatusCode::BAD_GATEWAY),
        };
        match (status, self) {
            (Some(status), error) => {
                tracing::warn!("{error}");
                (status, error.to_string()).into_response()
            }
            (None, Error::Workflow(error)) => error.into_response(),
            (None, error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response(),
        }
    }
}

/// The endpoints of the workflow hub: browse the catalog and install an entry as a private
/// workflow. All of them need a signed-in user.
pub struct HubController;

impl HubController {
    pub fn routes() -> Router<Arc<AppState>> {
        Router::new()
            .route(HubRouting::INDEX_PATH, get(Self::index))
            .route(HubRouting::ENTRY_PATH, get(Self::entry))
            .route(HubRouting::INSTALL_PATH, post(Self::install))
    }

    /// The hub access, or [`Error::Disabled`].
    ///
    /// # Arguments
    /// * `state` - backend state
    fn hub(state: &AppState) -> Result<Arc<HubClient>, Error> {
        state.hub().ok_or(Error::Disabled)
    }

    /// The catalog: one line per entry, from the cached index (marked stale when the hub could
    /// not be reached for a refresh).
    async fn index(
        State(state): State<Arc<AppState>>,
        _user: RequireUser,
    ) -> Result<Json<HubIndexResponse>, Error> {
        let hub = Self::hub(&state)?;
        let served = hub.index().await?;
        Ok(Json(HubIndexResponse {
            entries: served.snapshot.index.entries.clone(),
            fetched_at: served.snapshot.fetched_at,
            stale: served.stale,
            official: hub.location().is_official(),
        }))
    }

    /// One entry with everything the install dialog shows. It is verified (checksum, format and
    /// the rules of the hub) before it is returned.
    ///
    /// # Arguments
    /// * `id` - id of the entry in the hub
    async fn entry(
        State(state): State<Arc<AppState>>,
        _user: RequireUser,
        Path(id): Path<String>,
    ) -> Result<Json<HubEntryResponse>, Error> {
        let hub = Self::hub(&state)?;
        let entry = hub.entry(&id).await?;
        Ok(Json(HubEntryResponse {
            id,
            entry: (*entry).clone(),
            official: hub.location().is_official(),
        }))
    }

    /// Installs an entry: a private workflow owned by the caller, made from the verified entry
    /// with the same validators as a saved workflow. The copy has no link to the hub. Hub
    /// entries have no local source, so nothing has to be chosen afterwards.
    ///
    /// # Arguments
    /// * `id` - id of the entry in the hub
    async fn install(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        Path(id): Path<String>,
    ) -> Result<Json<ImportedWorkflowResponse>, Error> {
        let hub = Self::hub(&state)?;
        let entry = hub.entry(&id).await?;
        let mut exported = entry.export.clone();
        exported.configuration.normalize_contact();
        check_description_length(&exported.description)?;
        WorkflowIntegrationsController::validate_configuration(&exported.configuration)?;
        let needs_location = exported.needs_location();
        let response = WorkflowIntegrationsController::create_private(
            &state,
            &user,
            exported.name,
            exported.description,
            exported.configuration,
            needs_location,
        )
        .await?;
        Ok(response)
    }
}
