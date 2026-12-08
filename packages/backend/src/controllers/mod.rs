mod groups_controller;
mod hub_controller;
mod llm_controller;
mod login_controller;
mod projects_controller;
mod reference_controller;
mod runs_controller;
#[cfg(feature = "integration")]
mod runtime_controller;
mod shares_controller;
mod users_controller;
mod utilities_controller;
mod worker_controller;
mod workflow_integrations_controllers;

// Re-export controllers for easier access
pub use groups_controller::GroupsController;
pub use hub_controller::HubController;
pub use llm_controller::LlmController;
pub use login_controller::LoginController;
pub use projects_controller::ProjectsController;
pub use reference_controller::ReferenceController;
pub use runs_controller::RunsController;
#[cfg(feature = "integration")]
pub use runtime_controller::RuntimeController;
pub use shares_controller::SharesController;
pub use users_controller::UsersController;
pub use utilities_controller::UtilitiesController;
pub use worker_controller::WorkerController;
pub use workflow_integrations_controllers::WorkflowIntegrationsController;

/// HTTP tests of the container runtime routes of the desktop
#[cfg(all(test, feature = "integration"))]
mod runtime_http_tests;

/// HTTP-level authorization tests over the full router
#[cfg(all(test, feature = "integration"))]
mod authorization_http_tests;

/// HTTP-level tests of the project text file endpoints
#[cfg(all(test, feature = "integration"))]
mod project_text_http_tests;

/// HTTP-level tests of file and folder downloads
#[cfg(all(test, feature = "integration"))]
mod download_http_tests;

/// HTTP-level tests of the worker protocol
#[cfg(all(test, feature = "integration"))]
mod worker_http_tests;

/// HTTP-level tests of the global reference data
#[cfg(all(test, feature = "integration"))]
mod reference_http_tests;

/// HTTP-level tests of local workflow uploads
#[cfg(all(test, feature = "integration"))]
mod workflow_upload_http_tests;

/// HTTP-level tests of the background download of remote workflow repositories
#[cfg(all(test, feature = "integration"))]
mod workflow_prefetch_http_tests;

/// HTTP-level tests of the workflow schemas endpoint
#[cfg(all(test, feature = "integration"))]
mod workflow_schemas_http_tests;

/// HTTP-level tests of the Markdown workflow description
#[cfg(all(test, feature = "integration"))]
mod workflow_description_http_tests;

/// HTTP-level tests of copying a workflow
#[cfg(all(test, feature = "integration"))]
mod workflow_copy_http_tests;

/// HTTP-level tests of workflow export and import
#[cfg(all(test, feature = "integration"))]
mod workflow_exchange_http_tests;

/// HTTP-level tests of the nf-core index endpoints
#[cfg(all(test, feature = "integration"))]
mod nf_core_http_tests;

/// HTTP-level tests of the engine parameter allowlist
#[cfg(all(test, feature = "integration"))]
mod engine_parameters_http_tests;

/// HTTP-level tests of the workflow hub endpoints
#[cfg(all(test, feature = "integration"))]
mod hub_http_tests;
/// HTTP-level tests of the LLM endpoints
#[cfg(all(test, feature = "integration"))]
mod llm_http_tests;
