use dioxus::prelude::*;
use macworp_core::{
    hub::{HubIndexResponse, InstalledState},
    responses::WorkflowIntegrationResponse,
};

use super::{card::HubCard, detail::HubDetail};
use crate::{
    components::{
        icon::{Icon, IconName},
        EmptyState, ErrorAlert, Spinner,
    },
    configuration::Configuration,
    hub_filter::{engines_present, filter_entries, tags_present, HUB_FILTER},
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

/// Why the catalog is not shown.
#[derive(Clone, Debug, PartialEq)]
enum Unavailable {
    /// The administrator turned the hub off on this server
    TurnedOff,
    /// Loading failed (reason)
    Failed(String),
}

/// The Hub page: the catalog of ready-made workflows with search, engine and tag filters. Shows
/// a note when the hub is not the official one or the shown copy is out of date, and a
/// "turned off" state when the administrator disabled the hub.
#[component]
pub fn Index<S: IsStorage + 'static, R: IsRouter>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();

    let mut catalog: Resource<Result<HubIndexResponse, Unavailable>> =
        use_resource(move || async move {
            let session = Session::new(storage, config).map_err(Unavailable::Failed)?;
            match session.client.hub().index(&session.jwt).await {
                Ok(response) => Ok(response),
                Err(error) if error.is_locked() => Err(Unavailable::TurnedOff),
                Err(error) => Err(Unavailable::Failed(error.to_string())),
            }
        });
    // The user's own workflows, to mark entries that are already installed; the marks are
    // left out when this cannot be loaded
    let own_workflows: Resource<Vec<WorkflowIntegrationResponse>> =
        use_resource(move || async move {
            let Ok(session) = Session::new(storage, config) else {
                return Vec::new();
            };
            session
                .client
                .workflow_integrations()
                .workflow_integrations(&session.jwt, false)
                .await
                .unwrap_or_default()
        });
    // Entry whose dialog is open
    let mut selected: Signal<Option<String>> = use_signal(|| None);
    let filter = HUB_FILTER.read().clone();
    // Relation of the open entry to the user's workflows, for the dialog
    let selected_installed = match (&*catalog.read(), selected()) {
        (Some(Ok(response)), Some(id)) => response
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| {
                InstalledState::of(entry, &own_workflows.read().clone().unwrap_or_default())
            })
            .unwrap_or(InstalledState::NotInstalled),
        _ => InstalledState::NotInstalled,
    };

    rsx! {
        div {
            class: "d-flex flex-wrap justify-content-between gap-2 mb-3",
            h1 { "Workflow hub" }
            div {
                class: "d-flex flex-wrap gap-2",
                button {
                    r#type: "button",
                    class: "btn btn-outline-secondary h-fit-content",
                    title: "Load the catalog again",
                    onclick: move |_| catalog.restart(),
                    Icon { name: IconName::Refresh, class: "me-1" }
                    "Reload"
                }
                Link {
                    class: "btn btn-outline-secondary h-fit-content",
                    to: R::workflow_integration_index_route(),
                    title: "Your own workflow integrations",
                    Icon { name: IconName::Diagram, class: "me-1" }
                    "My workflow integrations"
                }
            }
        }
        match &*catalog.read() {
            None => rsx! { Spinner {} },
            Some(Err(Unavailable::TurnedOff)) => rsx! {
                EmptyState { text: "The workflow hub is turned off on this server." }
            },
            Some(Err(Unavailable::Failed(reason))) => rsx! {
                ErrorAlert { action: "load the workflow hub", error: reason.clone() }
            },
            Some(Ok(response)) => rsx! {
                if !response.official {
                    div {
                        class: "alert alert-warning",
                        role: "note",
                        "This is not the official hub. Its workflows are chosen by the administrator of this server."
                    }
                }
                if response.stale {
                    div {
                        class: "alert alert-info",
                        role: "status",
                        "The hub could not be reached, this is an older copy of the catalog."
                    }
                }
                if response.entries.is_empty() {
                    EmptyState { text: "The hub has no workflows yet." }
                } else {
                    {
                        let visible = filter_entries(&response.entries, &filter);
                        rsx! {
                            input {
                                r#type: "search",
                                id: "hub-search",
                                "data-autofocus": "true",
                                class: "form-control mb-2",
                                placeholder: "Search title, description or tag…",
                                aria_label: "Search the hub by title, description or tag",
                                autocomplete: "off",
                                value: "{filter.query}",
                                oninput: move |event| HUB_FILTER.write().query = event.value(),
                            }
                            div {
                                class: "d-flex flex-wrap gap-2 mb-2",
                                for engine in engines_present(&response.entries) {
                                    {
                                        let active = filter.has_engine(&engine);
                                        let toggled = engine.clone();
                                        rsx! {
                                            button {
                                                key: "{engine}",
                                                r#type: "button",
                                                class: if active { "btn btn-sm rounded-pill btn-primary" } else { "btn btn-sm rounded-pill btn-outline-secondary" },
                                                aria_pressed: "{active}",
                                                onclick: move |_| HUB_FILTER.write().toggle_engine(&toggled),
                                                "{engine}"
                                            }
                                        }
                                    }
                                }
                            }
                            div {
                                class: "d-flex flex-wrap gap-2 mb-3",
                                for tag in tags_present(&response.entries) {
                                    {
                                        let active = filter.has_tag(&tag);
                                        let toggled = tag.clone();
                                        rsx! {
                                            button {
                                                key: "{tag}",
                                                r#type: "button",
                                                class: if active { "btn btn-sm rounded-pill btn-primary" } else { "btn btn-sm rounded-pill btn-outline-secondary" },
                                                aria_pressed: "{active}",
                                                onclick: move |_| HUB_FILTER.write().toggle_tag(&toggled),
                                                "{tag}"
                                            }
                                        }
                                    }
                                }
                            }
                            if visible.is_empty() {
                                EmptyState {
                                    text: "No workflow matches.",
                                    button {
                                        r#type: "button",
                                        class: "btn btn-sm btn-secondary",
                                        onclick: move |_| HUB_FILTER.write().clear(),
                                        "Clear filters"
                                    }
                                }
                            } else {
                                div {
                                    class: "d-flex flex-column gap-2",
                                    for entry in visible {
                                        HubCard {
                                            key: "{entry.id}",
                                            entry: entry.clone(),
                                            installed: InstalledState::of(entry, &own_workflows.read().clone().unwrap_or_default()),
                                            on_open: move |id| selected.set(Some(id)),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        }
        HubDetail::<S, R> {
            selected,
            installed: selected_installed,
            on_close: move |_| selected.set(None),
        }
    }
}
