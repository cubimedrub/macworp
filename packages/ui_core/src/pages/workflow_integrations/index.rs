use crate::components::icon::{Icon, IconName};
use dioxus::prelude::*;
use macworp_core::responses::WorkflowIntegrationResponse;
use thiserror::Error;

use crate::{
    client::Client,
    components::{use_feedback, EmptyState, OwnerlessBadge, ShowAll, Spinner},
    configuration::Configuration,
    router::IsRouter,
    runtime_status::workflow_hint,
    sharing::SharingEnabled,
    storage::IsStorage,
};

#[derive(Debug, Error)]
pub enum Error<S: IsStorage> {
    #[error("Config not loaded")]
    ConfigNotLoaded,
    #[error("Failed to fetch workflow integrations: {0}")]
    FetchProjects(#[from] crate::client::Error),
    #[error("Not logged in")]
    NotLoggedIn,
    #[error("{0}")]
    Storage(S::Error),
}

#[component]
pub fn Index<S: IsStorage + 'static, R: IsRouter>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();

    let show_all = ShowAll::<S>::from_context();
    let mut workflow_integrations: Resource<Result<Vec<WorkflowIntegrationResponse>, Error<S>>> =
        use_resource(move || async move {
            let jwt = storage
                .read()
                .jwt()
                .map_err(Error::Storage)?
                .ok_or(Error::NotLoggedIn)?;

            let config = config.read().clone();
            let all = show_all.is_active();

            Client::new(config.base_url().to_string(), config.timeout())
                .workflow_integrations()
                .workflow_integrations(&jwt, all)
                .await
                .map_err(Error::FetchProjects)
        });

    let sharing = SharingEnabled::from_context().is_enabled();
    let mut feedback = use_feedback();
    // Id, name and "folder still to choose" of the workflow imported last
    let mut imported: Signal<Option<(i64, String, bool)>> = use_signal(|| None);
    // Remounts the file input after each pick (browsers fire no change event for the same name)
    let mut import_input_generation = use_signal(|| 0u32);

    rsx! {
        div {
            class: "d-flex justify-content-between mb-3",
            h1 {
                "Workflow integrations"
            }
            div {
                class: "d-flex flex-wrap gap-2",
                label {
                    class: "btn btn-outline-secondary h-fit-content mb-0",
                    r#for: "workflow-integration-import",
                    title: "Create a workflow integration from an exported file",
                    Icon { name: IconName::FileImport, class: "me-1" }
                    "Import"
                    input {
                        key: "{import_input_generation}",
                        id: "workflow-integration-import",
                        class: "visually-hidden",
                        r#type: "file",
                        accept: ".json,application/json",
                        disabled: feedback.is_busy(),
                        onchange: move |event| async move {
                            if let Some(file) = event.files().into_iter().next() {
                                let result = feedback
                                    .run("import the workflow integration", async {
                                        let bytes = file.read_bytes().await.map_err(|error| error.to_string())?;
                                        let jwt = storage
                                            .read()
                                            .jwt()
                                            .map_err(|error| error.to_string())?
                                            .ok_or_else(|| Error::<S>::NotLoggedIn.to_string())?;
                                        let config = config.read().clone();
                                        Client::new(config.base_url().to_string(), config.timeout())
                                            .workflow_integrations()
                                            .import(&jwt, bytes.to_vec())
                                            .await
                                            .map_err(|error| error.to_string())
                                    })
                                    .await;
                                if let Some(result) = result {
                                    imported.set(Some((
                                        result.workflow.id,
                                        result.workflow.name,
                                        result.needs_location,
                                    )));
                                    workflow_integrations.restart();
                                } else {
                                    imported.set(None);
                                }
                            }
                            import_input_generation += 1;
                        },
                    }
                }
                Link {
                    class: "btn btn-primary h-fit-content",
                    to: R::workflow_integration_new_route(),
                    title: "Create a new workflow integration",
                    Icon { name: IconName::Plus, class: "me-1" }
                    "New workflow integration"
                }
            }
        }
        {feedback.alerts()}
        if let Some((id, name, needs_location)) = imported() {
            div {
                class: "alert alert-success",
                role: "status",
                "Imported "
                Link { to: R::workflow_integration_route(id), "{name}" }
                ". It is private to you."
                if needs_location {
                    " Open it and choose the folder of the workflow before running it."
                }
            }
        }
        match &*workflow_integrations.read() {
            Some(Ok(workflow_integrations)) if workflow_integrations.is_empty() => rsx! {
                EmptyState { text: "No workflow integrations yet." }
            },
            Some(Ok(workflow_integrations)) => rsx! {
                ul {
                    class: "list-group",
                    for workflow_integration in workflow_integrations {
                        Link {
                            class: "list-group-item",
                            to: R::workflow_integration_route(workflow_integration.id),
                            "{workflow_integration.name}"
                            if sharing {
                                if workflow_integration.ownerless {
                                    OwnerlessBadge {}
                                } else if !workflow_integration.owner_username.is_empty() {
                                    span { class: "badge text-bg-light ms-2", "owner: {workflow_integration.owner_username}" }
                                }
                            }
                            if let Some(hint) = workflow_hint(workflow_integration.configuration().engine(), workflow_integration.configuration().container_runtimes()) {
                                span {
                                    class: "badge text-bg-warning ms-2",
                                    "unavailable"
                                }
                                div { class: "small", "{hint}" }
                            }
                            if !workflow_integration.description_excerpt().is_empty() {
                                div { class: "small text-muted text-truncate", "{workflow_integration.description_excerpt()}" }
                            }
                        }
                    }
                }
            },
            Some(Err(err)) => rsx! {
                div {
                    class: "alert alert-danger",
                    role: "alert",
                    ondoubleclick: move |_| workflow_integrations.restart(),
                    "{err}"
                }
            },
            None => rsx! {
                Spinner {}
            },
        }
    }
}
