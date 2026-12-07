use std::sync::Arc;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use futures_util::StreamExt;
use macworp_core::{
    entities::Role,
    requests::{
        CopyWorkflowIntegrationRequest, NewWorkflowIntegrationRequest, PreviewDescriptionRequest,
        UpdateWorkflowIntegrationRequest,
    },
    responses::{
        DescriptionPreviewResponse, ImportedWorkflowResponse, WorkflowIntegrationResponse,
    },
    routing::WorkflowIntegrationsRouting,
    workflow_configuration::{
        WorkflowConfiguration,
        exchange::{self, ExportedWorkflow, ImportError},
    },
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, EntityTrait, ModelTrait, QueryFilter, TransactionTrait,
};
use serde::Deserialize;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

use crate::{
    authentication::middleware::{ListScope, RequireUser},
    authorization::{Authorized, Editor, Owner, Principal, Resource, Viewer},
    models::{ActiveWorkflowIntegration, User, WorkflowIntegration, WorkflowIntegrationTable},
    state::State as AppState,
};

#[derive(Error, Debug)]
pub enum Error {
    #[error("{0}")]
    Database(#[from] sea_orm::DbErr),
    #[error("{0}")]
    Share(#[from] crate::authorization::ShareError),
    #[error("{0}")]
    Authentication(#[from] crate::authentication::error::Error),
    /// The remote source is invalid or unreachable and not cached
    #[error("{0}")]
    Source(#[from] crate::workflow_repository_cache::Error),
    /// The uploaded archive was rejected (unsafe, too big, not a zip), 400
    #[error("{0}")]
    Archive(crate::workflow_upload::Error),
    /// The request body exceeds `max_workflow_upload_bytes`, 413
    #[error("Upload is larger than {0} bytes")]
    UploadTooLarge(u64),
    /// The configured policy does not let this user create local workflows, 403
    #[error("Creating local workflows is not allowed for you on this server")]
    LocalWorkflowsForbidden,
    /// Uploads only apply to workflows with a local source, 409
    #[error("The workflow does not use a local source")]
    NotLocalSource,
    /// Receiving or installing the upload failed, 500
    #[error("{0}")]
    UploadIo(#[from] std::io::Error),
    /// A `Path` parameter has an invalid or oversized file/folder pattern, 400
    #[error("{0}")]
    InvalidPattern(String),
    /// The description is longer than `markdown::MAX_DESCRIPTION_BYTES`, 400
    #[error("The description is longer than {0} bytes")]
    DescriptionTooLong(usize),
    /// The imported file was rejected (not a valid export), 400; too large, 413
    #[error(transparent)]
    Import(#[from] ImportError),
    /// The blocking cache task failed
    #[error("Reading the workflow schemas failed")]
    SourceTask,
}

impl IntoResponse for Error {
    fn into_response(self) -> axum::response::Response {
        if let Error::Authentication(e) = self {
            return e.into_response();
        }
        tracing::error!("{self}");
        match self {
            Error::Archive(crate::workflow_upload::Error::Io(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
            Error::Archive(_) => (StatusCode::BAD_REQUEST, self.to_string()).into_response(),
            Error::UploadTooLarge(_) => {
                (StatusCode::PAYLOAD_TOO_LARGE, self.to_string()).into_response()
            }
            Error::LocalWorkflowsForbidden => {
                (StatusCode::FORBIDDEN, self.to_string()).into_response()
            }
            Error::NotLocalSource => (StatusCode::CONFLICT, self.to_string()).into_response(),
            Error::Import(ImportError::TooLarge) => {
                (StatusCode::PAYLOAD_TOO_LARGE, self.to_string()).into_response()
            }
            Error::Import(_) | Error::InvalidPattern(_) | Error::DescriptionTooLong(_) => {
                (StatusCode::BAD_REQUEST, self.to_string()).into_response()
            }
            Error::Source(crate::workflow_repository_cache::Error::Fetch { .. }) => {
                (StatusCode::BAD_GATEWAY, self.to_string()).into_response()
            }
            Error::Source(_) => (StatusCode::BAD_REQUEST, self.to_string()).into_response(),
            _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}

/// Query of the upload endpoint
#[derive(Debug, Deserialize)]
struct UploadQuery {
    /// Main script inside the archive; the current one is kept if omitted
    script: Option<std::path::PathBuf>,
}

/// Refuses a description longer than the limit.
///
/// # Arguments
/// * `description` - Markdown source of a workflow description
pub(crate) fn check_description_length(description: &str) -> Result<(), Error> {
    if description.len() > crate::markdown::MAX_DESCRIPTION_BYTES {
        return Err(Error::DescriptionTooLong(
            crate::markdown::MAX_DESCRIPTION_BYTES,
        ));
    }
    Ok(())
}

pub struct WorkflowIntegrationsController;

impl WorkflowIntegrationsController {
    pub fn routes(state: Arc<AppState>) -> Router<Arc<AppState>> {
        Router::new()
            .route(WorkflowIntegrationsRouting::INDEX_PATH, get(Self::index))
            .route(WorkflowIntegrationsRouting::NEW_PATH, post(Self::new))
            .route(WorkflowIntegrationsRouting::EDIT_PATH, get(Self::edit))
            .route(WorkflowIntegrationsRouting::DELETE_PATH, post(Self::delete))
            .route(WorkflowIntegrationsRouting::UPDATE_PATH, post(Self::update))
            .route(
                WorkflowIntegrationsRouting::SCHEMAS_PATH,
                get(Self::schemas),
            )
            .route(
                WorkflowIntegrationsRouting::PREFETCH_PATH,
                get(Self::prefetch),
            )
            .route(WorkflowIntegrationsRouting::UPLOAD_PATH, post(Self::upload))
            .route(
                WorkflowIntegrationsRouting::PREVIEW_DESCRIPTION_PATH,
                post(Self::preview_description),
            )
            .route(WorkflowIntegrationsRouting::EXPORT_PATH, get(Self::export))
            .route(WorkflowIntegrationsRouting::COPY_PATH, post(Self::copy))
            .route(
                WorkflowIntegrationsRouting::IMPORT_PATH,
                // One byte more than accepted, so `ExportedWorkflow::from_json` answers
                // with its own message instead of a bare body-limit error
                post(Self::import).layer(DefaultBodyLimit::max(exchange::MAX_FILE_BYTES + 1)),
            )
            .with_state(state)
    }

    /// Sends the workflow as an export file (Viewer): name, description and the configuration
    /// without machine-specific values, see `ExportedWorkflow::export`.
    async fn export(
        Authorized {
            model: workflow_integration,
            ..
        }: Authorized<WorkflowIntegration, Viewer>,
    ) -> impl IntoResponse {
        let exported = ExportedWorkflow::export(
            &workflow_integration.name,
            &workflow_integration.description,
            &workflow_integration.configuration,
        );
        (
            [
                (header::CONTENT_TYPE, "application/json".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    // Header values are ASCII; the client names the file from the content
                    format!(
                        "attachment; filename=\"{}\"",
                        exported.file_name().replace(|c: char| !c.is_ascii(), "_")
                    ),
                ),
            ],
            exported.to_json(),
        )
    }

    /// Creates a private workflow from an export file. The file is untrusted: it passes the
    /// same checks as a saved workflow, a local source is only accepted from users who may
    /// create local workflows, nothing in it is fetched or run here (a remote source is
    /// fetched when the workflow is first used or saved).
    ///
    /// The creator gets the Owner role, nothing is shared. A local source keeps the placeholder
    /// location, `needs_location` tells the client to ask for the folder.
    async fn import(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        body: Bytes,
    ) -> Result<Json<ImportedWorkflowResponse>, Error> {
        let mut exported = ExportedWorkflow::from_json(&body)?;
        exported.configuration.normalize_contact();
        if exported.name.trim().is_empty() {
            return Err(Error::InvalidPattern("The workflow has no name".into()));
        }
        check_description_length(&exported.description)?;
        Self::validate_configuration(&exported.configuration)?;
        if exported.configuration.source().is_local() && !state.may_create_local_workflows(&user) {
            return Err(Error::LocalWorkflowsForbidden);
        }
        let needs_location = exported.needs_location();
        Self::create_private(
            &state,
            &user,
            exported.name,
            exported.description,
            exported.configuration,
            needs_location,
        )
        .await
    }

    /// Creates a copy of a workflow (any role that can see it, so shared and public workflows can
    /// be forked into an own editable one). The copy is private, owned by the caller and has no
    /// link to the original; no shares are copied.
    ///
    /// A local source needs the permission to create local workflows. On a server the copy must
    /// not point at the original's uploaded files, so it gets the placeholder location and
    /// `needs_location` is set (the files are uploaded again); on the desktop the folder is kept.
    async fn copy(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: original,
            user,
            ..
        }: Authorized<WorkflowIntegration, Viewer>,
        payload: Option<Json<CopyWorkflowIntegrationRequest>>,
    ) -> Result<Json<ImportedWorkflowResponse>, Error> {
        let name = payload
            .and_then(|Json(request)| request.name)
            .unwrap_or_else(|| format!("{} (copy)", original.name));
        if name.trim().is_empty() {
            return Err(Error::InvalidPattern("The workflow needs a name".into()));
        }
        let mut configuration = original.configuration.clone();
        let is_local = configuration.source().is_local();
        if is_local && !state.may_create_local_workflows(&user) {
            return Err(Error::LocalWorkflowsForbidden);
        }
        let needs_location = is_local && !state.config().allow_local_paths();
        if needs_location {
            configuration = ExportedWorkflow::export(&name, &original.description, &configuration)
                .configuration;
        }
        Self::create_private(
            &state,
            &user,
            name,
            original.description.clone(),
            configuration,
            needs_location,
        )
        .await
    }

    /// Stores a new workflow owned by `user` and shared with nobody.
    ///
    /// # Arguments
    /// * `state` - backend state
    /// * `user` - the creator, who gets the Owner role
    /// * `name` - name of the workflow
    /// * `description` - description (Markdown)
    /// * `configuration` - already validated configuration
    /// * `needs_location` - passed on to the response
    pub(crate) async fn create_private(
        state: &AppState,
        user: &User,
        name: String,
        description: String,
        configuration: WorkflowConfiguration,
        needs_location: bool,
    ) -> Result<Json<ImportedWorkflowResponse>, Error> {
        let new_workflow_integration = ActiveWorkflowIntegration::builder()
            .set_name(name)
            .set_description(description)
            .set_owner_id(user.id)
            .set_configuration(configuration);
        let transaction = state.db().begin().await?;
        let workflow_integration: WorkflowIntegration =
            new_workflow_integration.insert(&transaction).await?.into();
        WorkflowIntegration::shares(&transaction, workflow_integration.id)
            .grant(Principal::User(user.id), Role::Owner)
            .await?;
        transaction.commit().await?;

        let mut workflow = WorkflowIntegrationResponse::from(workflow_integration);
        workflow.owner_username = user.username.clone();
        workflow.my_role = Some(Role::Owner);
        Ok(Json(ImportedWorkflowResponse {
            workflow,
            needs_location,
        }))
    }

    /// The checks every stored configuration passes, on save and on import.
    ///
    /// # Arguments
    /// * `configuration` - the configuration a client sent or a file contained
    pub(crate) fn validate_configuration(
        configuration: &WorkflowConfiguration,
    ) -> Result<(), Error> {
        configuration
            .validate_path_patterns()
            .map_err(Error::InvalidPattern)?;
        configuration
            .validate_engine_version()
            .map_err(Error::InvalidPattern)?;
        configuration
            .validate_engine_parameters()
            .map_err(|error| Error::InvalidPattern(error.to_string()))?;
        configuration
            .validate_images()
            .map_err(|error| Error::InvalidPattern(error.to_string()))?;
        configuration
            .validate_contact()
            .map_err(Error::InvalidPattern)?;
        configuration
            .validate_container_runtimes()
            .map_err(Error::InvalidPattern)?;
        configuration
            .validate_parameter_names()
            .map_err(Error::InvalidPattern)?;
        configuration
            .validate_script_path()
            .map_err(Error::InvalidPattern)?;
        if !configuration
            .source()
            .is_supported_by(configuration.engine())
        {
            return Err(Error::InvalidPattern(format!(
                "The {} engine cannot run a {} source",
                configuration.engine(),
                configuration.source()
            )));
        }
        Ok(())
    }

    /// Renders a Markdown description for the editor's preview. Needs a signed-in user only: the
    /// text is not stored and the length is limited like a saved description.
    async fn preview_description(
        RequireUser(_user): RequireUser,
        Json(payload): Json<PreviewDescriptionRequest>,
    ) -> Result<Json<DescriptionPreviewResponse>, Error> {
        check_description_length(&payload.description)?;
        Ok(Json(DescriptionPreviewResponse {
            html: crate::markdown::render_markdown(&payload.description),
        }))
    }

    /// Lists the workflows the user holds at least the Viewer role on, with `?all=true`
    /// (administrators only) every workflow.
    async fn index(
        State(state): State<Arc<AppState>>,
        scope: ListScope,
    ) -> Result<Json<Vec<WorkflowIntegrationResponse>>, Error> {
        let owned_workflow_integrations: Vec<WorkflowIntegration> =
            WorkflowIntegrationTable::find()
                .filter(scope.filter(WorkflowIntegration::visible_to(scope.user.id, Role::Viewer)))
                .all(state.db())
                .await
                .map_err(Error::Database)?;
        let owners = User::usernames(
            state.db(),
            owned_workflow_integrations
                .iter()
                .filter_map(|w| w.owner_id),
        )
        .await?;
        let ownerless = WorkflowIntegration::ownerless_among(
            state.db(),
            owned_workflow_integrations.iter().map(|w| w.id),
        )
        .await?;

        Ok(Json(
            owned_workflow_integrations
                .into_iter()
                .map(|workflow_integration| {
                    let is_ownerless = ownerless.contains(&workflow_integration.id);
                    let owner = workflow_integration
                        .owner_id
                        .and_then(|id| owners.get(&id).cloned());
                    let mut response = WorkflowIntegrationResponse::from(workflow_integration);
                    response.owner_username = owner.unwrap_or_default();
                    response.ownerless = is_ownerless;
                    response
                })
                .collect(),
        ))
    }

    #[allow(clippy::new_ret_no_self)]
    async fn new(
        State(state): State<Arc<AppState>>,
        RequireUser(user): RequireUser,
        Json(payload): Json<NewWorkflowIntegrationRequest>,
    ) -> Result<Json<WorkflowIntegrationResponse>, Error> {
        check_description_length(&payload.description)?;
        let new_workflow_integration = ActiveWorkflowIntegration::builder()
            .set_name(payload.name.clone())
            .set_description(payload.description)
            .set_owner_id(user.id)
            .set_configuration(Self::initial_configuration(&state, &user));

        let txn = state.db().begin().await?;
        let workflow_integration: WorkflowIntegration =
            new_workflow_integration.insert(&txn).await?.into();
        WorkflowIntegration::shares(&txn, workflow_integration.id)
            .grant(Principal::User(user.id), Role::Owner)
            .await?;
        txn.commit().await?;

        let mut response = WorkflowIntegrationResponse::from(workflow_integration);
        response.owner_username = user.username.clone();
        response.my_role = Some(Role::Owner);

        Ok(Json(response))
    }

    /// Configuration of a new workflow: the default, but with a remote source where the policy
    /// does not let the user create local workflows.
    ///
    /// # Arguments
    /// * `state` - Backend state holding the policy
    /// * `user` - The creating user
    fn initial_configuration(
        state: &AppState,
        user: &crate::models::User,
    ) -> macworp_core::workflow_configuration::WorkflowConfiguration {
        use macworp_core::workflow_configuration::source::{RemoteSource, Source};
        let mut configuration =
            macworp_core::workflow_configuration::WorkflowConfiguration::default();
        if !state.may_create_local_workflows(user) {
            *configuration.source_mut() = Source::Remote(RemoteSource::default());
        }
        configuration
    }

    async fn edit(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            role,
            ..
        }: Authorized<WorkflowIntegration, Viewer>,
    ) -> Result<Json<WorkflowIntegrationResponse>, Error> {
        let owner_username = User::usernames(state.db(), workflow_integration.owner_id)
            .await?
            .into_values()
            .next()
            .unwrap_or_default();
        let ownerless = WorkflowIntegration::ownerless_among(state.db(), [workflow_integration.id])
            .await?
            .contains(&workflow_integration.id);
        let mut response = WorkflowIntegrationResponse::from(workflow_integration);
        response.owner_username = owner_username;
        response.ownerless = ownerless;
        response.my_role = Some(role);

        Ok(Json(response))
    }

    /// Schemas shipped with the workflow (Viewer). A remote source is fetched into the
    /// repository cache first (no network if already cached).
    async fn schemas(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            ..
        }: Authorized<WorkflowIntegration, Viewer>,
    ) -> Result<Json<macworp_core::responses::WorkflowSchemasResponse>, Error> {
        use macworp_core::workflow_configuration::{engine::Engine, source::Source};
        let cache = state.workflow_repository_cache();
        let mut configuration = workflow_integration.configuration.clone();
        state.confine_local_source(workflow_integration.id, &mut configuration);
        state.pin_local_source(&mut configuration);
        let storage = state.config().storage_directory();
        // Builds are local only: a remote source (localized to a checkout below) lists none
        let is_local = configuration.source().is_local();
        let response = tokio::task::spawn_blocking(move || {
            let provenance = cache.localize(&mut configuration)?;
            let Source::Local(local) = configuration.source() else {
                return Ok(Default::default());
            };
            let directory = macworp_core::paths::resolve_in_storage(&storage, local.location());
            let cwl_script =
                (configuration.engine() == &Engine::Cwl).then(|| local.script().clone());
            let mut schemas = crate::workflow_repository_cache::WorkflowRepositoryCache::schemas(
                &directory,
                cwl_script.as_deref(),
            );
            schemas.commit = provenance.map(|p| p.commit);
            if is_local {
                schemas.dockerfiles =
                    crate::workflow_repository_cache::WorkflowRepositoryCache::dockerfiles(
                        &directory,
                    );
            }
            Ok::<_, crate::workflow_repository_cache::Error>(schemas)
        })
        .await
        .map_err(|_| Error::SourceTask)??;
        Ok(Json(response))
    }

    /// State of the background download of the workflow's remote repository (Editor), started
    /// by `update`.
    async fn prefetch(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            ..
        }: Authorized<WorkflowIntegration, Editor>,
    ) -> Json<macworp_core::responses::PrefetchResponse> {
        Json(state.prefetch_status(workflow_integration.id))
    }

    /// Replaces the files of a local workflow by an uploaded zip archive (Editor). The body is
    /// streamed to a temporary file (at most `max_workflow_upload_bytes`), extracted with path,
    /// symlink, size and file count checks and installed as a new version below
    /// `<storage_path>/workflows/local/<id>`; runs started before keep the version they use, a
    /// rejected archive leaves the previous version in place.
    async fn upload(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            role,
            user,
            ..
        }: Authorized<WorkflowIntegration, Editor>,
        Query(query): Query<UploadQuery>,
        request: Request,
    ) -> Result<Json<WorkflowIntegrationResponse>, Error> {
        use macworp_core::workflow_configuration::source::Source;
        if !state.may_create_local_workflows(&user) {
            return Err(Error::LocalWorkflowsForbidden);
        }
        let mut configuration = workflow_integration.configuration.clone();
        if !matches!(configuration.source(), Source::Local(_)) {
            return Err(Error::NotLocalSource);
        }
        state.confine_local_source(workflow_integration.id, &mut configuration);
        let Source::Local(local) = configuration.source_mut() else {
            return Err(Error::NotLocalSource);
        };
        let workflow_directory = state.config().resolve_storage_path(local.location());
        let target =
            crate::workflow_upload::WorkflowUpload::new_version_directory(&workflow_directory);
        if let Some(script) = query.script {
            *local.script_mut() = macworp_core::paths::sanitize_relative(&script);
        }
        let script = local.script().clone();

        // Stream to a temporary file next to the target (same filesystem, cleaned up below).
        let limit = state.config().max_workflow_upload_bytes();
        tokio::fs::create_dir_all(&workflow_directory).await?;
        let archive = workflow_directory.join(format!(".upload-{}.zip", uuid::Uuid::now_v7()));
        let received = Self::receive(request, &archive, limit).await;
        let installed = match received {
            Ok(()) => {
                let limits = state.config().workflow_upload_limits();
                let (archive_path, target_path) = (archive.clone(), target.clone());
                tokio::task::spawn_blocking(move || {
                    crate::workflow_upload::WorkflowUpload::install(
                        &archive_path,
                        &target_path,
                        &script,
                        &limits,
                    )
                })
                .await
                .map_err(|_| Error::SourceTask)
                .and_then(|r| r.map_err(Error::Archive))
            }
            Err(error) => Err(error),
        };
        let _ = tokio::fs::remove_file(&archive).await;
        let installed = installed?;
        // Older versions go unless a queued or running run uses them
        if let Err(error) = state
            .prune_local_workflow(workflow_integration.id, true)
            .await
        {
            tracing::warn!(%error, "could not remove old workflow versions");
        }
        tracing::info!(
            files = installed.files,
            bytes = installed.bytes,
            "installed uploaded workflow"
        );

        let mut active: ActiveWorkflowIntegration = workflow_integration.into();
        active.configuration = Set(configuration);
        let updated: WorkflowIntegration = active.update(state.db()).await?;
        let owner_username = User::usernames(state.db(), updated.owner_id)
            .await?
            .into_values()
            .next()
            .unwrap_or_default();
        let mut response = WorkflowIntegrationResponse::from(updated);
        response.owner_username = owner_username;
        response.my_role = Some(role);
        Ok(Json(response))
    }

    /// Writes the request body to `path`, failing once more than `limit` bytes arrived.
    ///
    /// # Arguments
    /// * `request` - Request whose body is the archive
    /// * `path` - File to create
    /// * `limit` - Largest accepted body in bytes
    async fn receive(request: Request, path: &std::path::Path, limit: u64) -> Result<(), Error> {
        let mut file = tokio::fs::File::create(path).await?;
        let mut stream = request.into_body().into_data_stream();
        let mut received = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| std::io::Error::other(e.to_string()))?;
            received += chunk.len() as u64;
            if received > limit {
                return Err(Error::UploadTooLarge(limit));
            }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(())
    }

    async fn delete(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            ..
        }: Authorized<WorkflowIntegration, Owner>,
    ) -> Result<http::StatusCode, Error> {
        let txn = state.db().begin().await?;
        WorkflowIntegration::shares(&txn, workflow_integration.id)
            .delete_all()
            .await?;
        let id = workflow_integration.id;
        workflow_integration.delete(&txn).await?;
        txn.commit().await?;
        state.forget_prefetch(id);
        // Files of queued or running runs stay until those finish, the periodic cleanup removes them then
        if let Err(error) = state.prune_local_workflow(id, false).await {
            tracing::warn!(%error, "could not remove uploaded workflow");
        }

        Ok(http::StatusCode::OK)
    }

    async fn update(
        State(state): State<Arc<AppState>>,
        Authorized {
            model: workflow_integration,
            role,
            user,
            ..
        }: Authorized<WorkflowIntegration, Editor>,
        Json(mut payload): Json<UpdateWorkflowIntegrationRequest>,
    ) -> Result<Json<WorkflowIntegrationResponse>, Error> {
        use macworp_core::workflow_configuration::source::Source;
        check_description_length(&payload.description)?;
        payload.configuration.normalize_contact();
        Self::validate_configuration(&payload.configuration)?;
        // Switching a workflow to a local source is creating a local workflow
        let becomes_local = matches!(payload.configuration.source(), Source::Local(_))
            && !matches!(
                workflow_integration.configuration.source(),
                Source::Local(_)
            );
        if becomes_local && !state.may_create_local_workflows(&user) {
            return Err(Error::LocalWorkflowsForbidden);
        }
        let mut active: ActiveWorkflowIntegration = workflow_integration.into();
        active.name = Set(payload.name);
        active.description = Set(payload.description);
        let mut configuration = payload.configuration;
        state.confine_local_source(active.id.clone().unwrap(), &mut configuration);
        active.configuration = Set(configuration);

        let updated: WorkflowIntegration = active.update(state.db()).await?;
        state.prefetch_workflow(updated.id, updated.configuration.clone());

        let owner_username = User::usernames(state.db(), updated.owner_id)
            .await?
            .into_values()
            .next()
            .unwrap_or_default();
        let ownerless = WorkflowIntegration::ownerless_among(state.db(), [updated.id])
            .await?
            .contains(&updated.id);
        let mut response = WorkflowIntegrationResponse::from(updated);
        response.owner_username = owner_username;
        response.ownerless = ownerless;
        response.my_role = Some(role);

        Ok(Json(response))
    }
}
