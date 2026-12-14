/// Path every API route is served below, by the backend and for every client (`<origin>/api`).
/// Frontend pages and API routes share path names (`/groups`, `/hub`, ...), so a reverse proxy
/// needs this prefix to tell them apart on one domain.
pub const API_PREFIX: &str = "/api";

pub trait IsRouting {
    const CONTROLLER_PATH: &str;

    fn controller_path() -> &'static str {
        Self::CONTROLLER_PATH
    }
}

pub struct UtilitiesRouting;
impl UtilitiesRouting {
    pub const HEALTHCHECK_PATH: &str = "/healthcheck";
    pub const VERSION_PATH: &str = "/version";
    /// GET: engines no worker can run
    pub const ENGINES_PATH: &str = "/engines";
    /// GET: pipelines of the public nf-core index
    pub const NF_CORE_PIPELINES_PATH: &str = "/nf-core/pipelines";
    /// GET: releases of one nf-core pipeline
    pub const NF_CORE_RELEASES_PATH: &str = "/nf-core/pipelines/{name}/releases";
    /// GET: which optional features the backend offers (`FeaturesResponse`), so the UI shows
    /// only what works
    pub const FEATURES_PATH: &str = "/features";
}

impl IsRouting for UtilitiesRouting {
    const CONTROLLER_PATH: &str = "/utilities";
}

/// Routes of the desktop app only (the backend has them with the `integration` feature): the
/// container runtime of the machine the backend runs on.
pub struct RuntimeRouting;
impl RuntimeRouting {
    /// GET: the container runtime status as last checked (`RuntimeStatus`)
    pub const STATUS_PATH: &str = "/status";
    /// POST: check the runtime again and return the status
    pub const REFRESH_PATH: &str = "/refresh";
    /// POST (`StartEngineRequest`): start the stopped container engine (a podman machine, Docker
    /// Desktop), 400 if that runtime is not stopped; returns the status once it answers
    pub const START_PATH: &str = "/start";
    /// POST (`AdjustMemoryRequest`): change the memory of the container VM and restart it,
    /// 409 while runs are queued or running; returns the status afterwards
    pub const MEMORY_PATH: &str = "/memory";
    /// GET: whether the computer is kept awake for the running workflows (`SleepStatus`)
    pub const SLEEP_PATH: &str = "/sleep";
}

impl IsRouting for RuntimeRouting {
    const CONTROLLER_PATH: &str = "/runtime";
}

/// Query parameter that carries a one-time token instead of the `Authorization` header, for
/// requests the browser makes itself (downloads) and so cannot add the header to.
pub const ONE_TIME_TOKEN_PARAM: &str = "one-time-token";

/// Query parameter of the download endpoint (`true`) that asks for a file to be sent for display
/// in the page instead of being saved.
pub const INLINE_PARAM: &str = "inline";

pub struct UsersRouting;
impl UsersRouting {
    /// GET: the authenticated user
    pub const CURRENT_PATH: &str = "/current";
    /// GET: users whose username starts with the query parameter `q`, to pick share principals
    pub const SEARCH_PATH: &str = "/search";
    /// GET (admin): all users, optionally filtered by the query parameter `q`
    pub const INDEX_PATH: &str = "/index";
    /// POST (admin): create a user
    pub const NEW_PATH: &str = "/new";
    /// POST (admin): change names, email and admin flag of a user
    pub const UPDATE_PATH: &str = "/update/{id}";
    /// POST (admin): set a new local password for a user
    pub const RESET_PASSWORD_PATH: &str = "/reset-password/{id}";
    /// POST (admin): block a user from logging in
    pub const DISABLE_PATH: &str = "/disable/{id}";
    /// POST (admin): lift the block of a user
    pub const ENABLE_PATH: &str = "/enable/{id}";
    /// POST (admin, or the user themselves): delete a user; resources they owned are handed over, left ownerless or deleted
    pub const DELETE_PATH: &str = "/delete/{id}";
    /// POST: issue a one-time token (`OneTimeTokenResponse`) for the authenticated user, see
    /// [`ONE_TIME_TOKEN_PARAM`]
    pub const ONE_TIME_TOKEN_PATH: &str = "/one-time-token";
}

impl IsRouting for UsersRouting {
    const CONTROLLER_PATH: &str = "/user";
}

pub struct LoginRouting;
impl LoginRouting {
    pub const WITH_LOCAL: &str = "/with-local";
    /// Revokes all tokens of the authenticated user.
    pub const LOGOUT_PATH: &str = "/logout";
    pub const LOGIN_PROVIDERS_PATH: &str = "/login-providers";
    pub const WITH_OPEN_ID_CONNECT: &str = "/with-oidc/{name}";
}

impl IsRouting for LoginRouting {
    const CONTROLLER_PATH: &str = "/login";
}

pub struct ProjectsRouting;
impl ProjectsRouting {
    pub const INDEX_PATH: &str = "/index";
    pub const NEW_PATH: &str = "/new";
    pub const EDIT_PATH: &str = "/edit/{id}";
    pub const DELETE_PATH: &str = "/delete/{id}";
    pub const UPLOAD_FILE_PATH: &str = "/upload-file/{id}";
    pub const CREATE_FOLDER_PATH: &str = "/create-folder/{id}";
    pub const DELETE_PATH_PATH: &str = "/delete-path/{id}";
    /// GET (Viewer): content of a small text file, query parameter `path`
    pub const READ_TEXT_PATH: &str = "/read-text/{id}";
    /// PUT (Editor): replace or create a small text file, query parameter `path`
    pub const WRITE_TEXT_PATH: &str = "/write-text/{id}";
    /// GET (Viewer): download of a file as is, or of a folder as a zip archive built while
    /// streaming. Query parameters: `path` (empty for the whole project) and optionally
    /// [`ONE_TIME_TOKEN_PARAM`] in place of the `Authorization` header.
    /// With the query parameter [`INLINE_PARAM`]`=true` a file of a displayable type (image, PDF,
    /// text, SVG, ...) is sent for display, not as an attachment.
    pub const DOWNLOAD_PATH: &str = "/download/{id}";
    /// GET (Viewer): size of a file (`ProjectFileSizeResponse`), which a viewer compares with the
    /// user's own auto-render setting before it loads the file; query parameter `path`; the
    /// reference prefix works as for [`Self::DOWNLOAD_PATH`]. 404 if it is not a file.
    pub const FILE_SIZE_PATH: &str = "/file-size/{id}";
    /// GET (Viewer): label of a result file (`ProjectFileMetadataResponse`) from its `.mmdata`
    /// sidecar, query parameter `path`; the reference prefix works as for
    /// [`Self::DOWNLOAD_PATH`]. Without a usable sidecar the header is the path. 404 if the file
    /// does not exist.
    pub const METADATA_PATH: &str = "/metadata/{id}";
    /// GET (Viewer): one page of a table file (`TablePage`; `.csv` `.tsv` `.xlsx` `.xlsm` `.ods`);
    /// query parameters `path`, `sheet` (spreadsheets, default the first sheet; 422 if unknown),
    /// `offset` (default 0), `limit` (default 50, at most 1000), `sort` (column index) and `desc`. The reference prefix works as for [`Self::DOWNLOAD_PATH`]. 404 if the
    /// file does not exist, 413 if it is too large to read, 422 for another format or a file that
    /// is no table.
    pub const TABLE_PATH: &str = "/table/{id}";
    /// GET (Viewer): sheet names (`TableSheets`) of a spreadsheet file (`.xlsx` `.xlsm` `.ods`),
    /// query parameter `path`; the reference prefix works as for [`Self::DOWNLOAD_PATH`]. 404 if
    /// the file does not exist, 413 if it is too large, 422 for another format or a broken file.
    pub const TABLE_SHEETS_PATH: &str = "/table-sheets/{id}";
}

impl IsRouting for ProjectsRouting {
    const CONTROLLER_PATH: &str = "/projects";
}

/// Routes of the global reference data, a project-like singleton. The `{id}` segment is
/// [`ReferenceRouting::SINGLETON_ID`]; it exists so the routes fit the shared authorization
/// extractor.
pub struct ReferenceRouting;
impl ReferenceRouting {
    /// Id of the only reference data row
    pub const SINGLETON_ID: i64 = 1;
    /// GET: files and folders below the query parameter `subpath`
    pub const EDIT_PATH: &str = "/edit/{id}";
    /// POST (Editor): upload a chunk of a file
    pub const UPLOAD_FILE_PATH: &str = "/upload-file/{id}";
    /// POST (Editor): create a folder
    pub const CREATE_FOLDER_PATH: &str = "/create-folder/{id}";
    /// POST (Editor): delete a file or folder
    pub const DELETE_PATH_PATH: &str = "/delete-path/{id}";
    /// GET (Viewer): download of a file as is, or of a folder as a zip archive built while
    /// streaming. Query parameters: `path` (empty for all reference data) and optionally
    /// [`ONE_TIME_TOKEN_PARAM`] in place of the `Authorization` header.
    pub const DOWNLOAD_PATH: &str = "/download/{id}";
}

impl IsRouting for ReferenceRouting {
    const CONTROLLER_PATH: &str = "/reference";
}

pub struct WorkflowIntegrationsRouting;
impl WorkflowIntegrationsRouting {
    pub const INDEX_PATH: &str = "/index";
    pub const NEW_PATH: &str = "/new";
    pub const EDIT_PATH: &str = "/edit/{id}";
    pub const DELETE_PATH: &str = "/delete/{id}";
    pub const UPDATE_PATH: &str = "/update/{id}";
    /// GET: schemas (`WorkflowSchemasResponse`) of the workflow, read from the cached checkout of
    /// a remote source or the local source; may fetch the repository
    pub const SCHEMAS_PATH: &str = "/schemas/{id}";
    /// GET (Editor): state of the background download of the workflow's remote repository
    /// (`PrefetchResponse`), started by `UPDATE_PATH`
    pub const PREFETCH_PATH: &str = "/prefetch/{id}";
    /// POST: replace the files of a local workflow by the zip archive in the request body (query
    /// parameter `script` optionally sets the main script); returns the updated workflow
    pub const UPLOAD_PATH: &str = "/upload/{id}";
    /// POST (any signed-in user): renders a Markdown description (`PreviewDescriptionRequest`) to
    /// sanitized HTML (`DescriptionPreviewResponse`) for the editor's preview
    pub const PREVIEW_DESCRIPTION_PATH: &str = "/preview-description";
    /// GET (Viewer): the workflow as a JSON file (`exchange::ExportedWorkflow`), sent as an
    /// attachment
    pub const EXPORT_PATH: &str = "/export/{id}";
    /// POST (any signed-in user): creates a private workflow from the JSON file in the request
    /// body, answers with `ImportedWorkflowResponse`
    pub const IMPORT_PATH: &str = "/import";
    /// POST (Viewer): creates a private copy owned by the caller (`CopyWorkflowIntegrationRequest`
    /// body), answers with `ImportedWorkflowResponse`
    pub const COPY_PATH: &str = "/copy/{id}";
}

impl IsRouting for WorkflowIntegrationsRouting {
    const CONTROLLER_PATH: &str = "/workflow-integrations";
}

/// Routes of the workflow hub, all for signed-in users; they answer 423 (locked) while the hub is
/// turned off, 404 for an unknown entry, and 503 while it cannot be reached and no copy of its index exists.
pub struct HubRouting;
impl HubRouting {
    /// GET: the catalog (`HubIndexResponse`)
    pub const INDEX_PATH: &str = "/index";
    /// GET: one verified entry (`HubEntryResponse`); 404 for an unknown id, 502 if the hub's file
    /// is not acceptable (checksum, format or rule violation)
    pub const ENTRY_PATH: &str = "/entry/{id}";
    /// POST: installs the entry as a private workflow owned by the caller, answers with
    /// `ImportedWorkflowResponse`; the copy has no link to the hub
    pub const INSTALL_PATH: &str = "/install/{id}";
}

impl IsRouting for HubRouting {
    const CONTROLLER_PATH: &str = "/hub";
}

/// Routes of the LLM help, all for signed-in users.
pub struct LlmRouting;
impl LlmRouting {
    /// GET: what is on offer for the user (`LlmStatusResponse`)
    pub const STATUS_PATH: &str = "/status";
    /// POST: stores the user's own provider and key (`SetOwnProviderRequest`), answers with the
    /// new `LlmStatusResponse`; 403 unless the administrator allows user keys, 400 for a kind
    /// without a fixed endpoint or unusable settings
    pub const SET_PATH: &str = "/provider";
    /// POST: removes the user's own provider and key, answers with the new `LlmStatusResponse`
    pub const DELETE_PATH: &str = "/provider/delete";
    /// POST: asks the provider why a run failed and streams the answer as plain text. Needs the
    /// Viewer role on the run's project; 400 when no provider is set up, 429 (with
    /// `Retry-After`) when the user's hourly limit is used up, 409 for an unreadable stored key,
    /// 502 when the provider fails
    pub const EXPLAIN_PATH: &str = "/explain/{run_id}";
    /// GET: the desktop user's providers (`LocalProvidersResponse`). Only the desktop app
    /// serves the five `/providers` routes (feature `integration`); the web backend answers 404.
    pub const LOCAL_LIST_PATH: &str = "/providers";
    /// POST: adds a provider (`AddLocalProviderRequest`), answers with the new list; 400 for
    /// unusable settings or a name that is taken
    pub const LOCAL_ADD_PATH: &str = "/providers/add";
    /// POST: removes a provider and its key (`LocalProviderNameRequest`), answers with the new
    /// list
    pub const LOCAL_REMOVE_PATH: &str = "/providers/remove";
    /// POST: chooses the provider requests go to (`SelectLocalProviderRequest`), answers with
    /// the new list
    pub const LOCAL_SELECT_PATH: &str = "/providers/select";
    /// POST: sends a one-word prompt to a provider (`LocalProviderNameRequest`), answers with a
    /// `TestProviderResponse` (also when the provider fails)
    pub const LOCAL_TEST_PATH: &str = "/providers/test";
}

impl IsRouting for LlmRouting {
    const CONTROLLER_PATH: &str = "/llm";
}

/// Routes for runs
pub struct RunsRouting;
impl RunsRouting {
    /// POST: queue a run on a project
    pub const START_PATH: &str = "/start/{project_id}";
    /// GET: runs of a project, newest first
    pub const INDEX_PATH: &str = "/index/{project_id}";
    /// GET: one run
    pub const GET_PATH: &str = "/get/{id}";
    /// POST: cancel a queued run or ask a worker to stop a running one
    pub const CANCEL_PATH: &str = "/cancel/{id}";
    /// GET: log chunks of a run after the query parameter `after` (a chunk `seq`)
    pub const LOGS_PATH: &str = "/logs/{id}";
    /// GET: newest run of a project that still has a workflow, optionally only for the query
    /// parameter `workflow_id`; its parameter values prefill the start dialog
    pub const LAST_PATH: &str = "/last/{project_id}";
}

impl IsRouting for RunsRouting {
    const CONTROLLER_PATH: &str = "/runs";
}

/// Routes workers call. `claim` is authenticated with the worker credential (Basic), everything
/// else with the per-run token returned by `claim` (`Run <token>`).
pub struct WorkerRouting;
impl WorkerRouting {
    /// POST: lease the oldest queued run, 204 if none is queued
    pub const CLAIM_PATH: &str = "/claim";
    /// POST: announce runtime and engines (Basic); repeated so the backend knows the worker is alive
    pub const ANNOUNCE_PATH: &str = "/announce";
    /// POST: extend the lease, the response says whether the run should be cancelled
    pub const HEARTBEAT_PATH: &str = "/heartbeat/{run_id}";
    /// POST: append log lines of the run
    pub const LOGS_PATH: &str = "/logs/{run_id}";
    /// POST: report the task progress of the engine
    pub const PROGRESS_PATH: &str = "/progress/{run_id}";
    /// POST: report the container runtime the worker chose for the run
    pub const RUNTIME_PATH: &str = "/runtime/{run_id}";
    /// POST: report how the run ended; the token stops working afterwards
    pub const FINISH_PATH: &str = "/finish/{run_id}";
}

impl IsRouting for WorkerRouting {
    const CONTROLLER_PATH: &str = "/worker";
}

/// Routes for groups of users
pub struct GroupsRouting;
impl GroupsRouting {
    /// GET: groups the user owns or is a member of
    pub const INDEX_PATH: &str = "/index";
    /// POST: create a group owned by the user
    pub const NEW_PATH: &str = "/new";
    /// GET: one group with its members
    pub const EDIT_PATH: &str = "/edit/{id}";
    /// POST: rename a group or change its description, owner only
    pub const UPDATE_PATH: &str = "/update/{id}";
    /// POST: delete a group and the shares granted to it, owner only
    pub const DELETE_PATH: &str = "/delete/{id}";
    /// POST: add a member, owner only
    pub const ADD_MEMBER_PATH: &str = "/add-member/{id}";
    /// POST: remove a member, owner only
    pub const REMOVE_MEMBER_PATH: &str = "/remove-member/{id}";
}

impl IsRouting for GroupsRouting {
    const CONTROLLER_PATH: &str = "/groups";
}

/// Routes for the shares of projects and workflows; `{kind}` is `projects` or `workflows`
pub struct SharesRouting;
impl SharesRouting {
    /// GET: all shares of a resource, owners only
    pub const LIST_PATH: &str = "/{kind}/{id}";
    /// POST: grant a role to a principal or replace its role, owners only
    pub const GRANT_PATH: &str = "/{kind}/{id}/grant";
    /// POST: remove the grant of a principal, owners only
    pub const REVOKE_PATH: &str = "/{kind}/{id}/revoke";
}

impl IsRouting for SharesRouting {
    const CONTROLLER_PATH: &str = "/shares";
}
