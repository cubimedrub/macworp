use dioxus::prelude::*;
use macworp_core::{
    hub::{HubEntryResponse, InstalledState},
    workflow_configuration::source::Source,
};

use crate::{
    components::{
        icon::{Icon, IconName},
        use_feedback, BusySpinner, ErrorAlert, MarkdownHtml, Modal, ModalSize, Spinner,
    },
    configuration::Configuration,
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

/// An entry as the dialog shows it: the verified entry and its description rendered by the
/// backend (`None` when rendering failed, the description is then left out).
type Loaded = (HubEntryResponse, Option<String>);

/// Props of [`HubDetail`]
#[derive(Clone, PartialEq, Props)]
pub struct HubDetailProps {
    /// Id of the entry to show; `None` keeps the dialog closed
    pub selected: ReadSignal<Option<String>>,
    /// How the selected entry relates to the user's own workflows
    pub installed: InstalledState,
    /// Called when the user closes the dialog
    pub on_close: Callback<()>,
}

/// The dialog of one hub entry: what it is, where its code comes from (repository and pinned
/// version), license, maintainers and contact, a warning that it runs code written by others,
/// and the Install button. A successful install opens the editor of the new workflow.
///
/// # Arguments
/// * `selected` - id of the entry, `None` while closed
/// * `installed` - whether the user already has this workflow
/// * `on_close` - called when the dialog is closed without installing
#[component]
pub fn HubDetail<S: IsStorage + 'static, R: IsRouter>(props: HubDetailProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let mut feedback = use_feedback();
    let is_open = use_memo(move || props.selected.read().is_some());

    let entry: Resource<Result<Option<Loaded>, String>> = use_resource(move || async move {
        let Some(id) = props.selected.read().clone() else {
            return Ok(None);
        };
        let session = Session::new(storage, config)?;
        let response = session
            .client
            .hub()
            .entry(&session.jwt, &id)
            .await
            .map_err(|error| error.to_string())?;
        let html = session
            .client
            .workflow_integrations()
            .preview_description(&session.jwt, response.entry.export.description.clone())
            .await
            .ok();
        Ok(Some((response, html)))
    });

    let install = move |_| {
        let Some(id) = props.selected.read().clone() else {
            return;
        };
        spawn(async move {
            let installed = feedback
                .run("install the workflow", async {
                    let session = Session::new(storage, config)?;
                    session
                        .client
                        .hub()
                        .install(&session.jwt, &id)
                        .await
                        .map_err(|error| error.to_string())
                })
                .await;
            if let Some(installed) = installed {
                navigator().push(R::workflow_integration_route(installed.workflow.id));
            }
        });
    };

    let loaded = entry.read();
    let title = match &*loaded {
        Some(Ok(Some((response, _)))) => response.entry.title.clone(),
        _ => "Workflow hub".to_string(),
    };
    let can_install = matches!(&*loaded, Some(Ok(Some(_)))) && !feedback.is_busy();
    rsx! {
        Modal {
            is_open,
            on_close: move |_| {
                feedback.clear();
                props.on_close.call(());
            },
            size: ModalSize::Lg,
            scrollable: true,
            title: rsx! { "{title}" },
            footer: rsx! {
                button {
                    r#type: "button",
                    class: "btn btn-secondary",
                    onclick: move |_| {
                        feedback.clear();
                        props.on_close.call(());
                    },
                    "Cancel"
                }
                button {
                    r#type: "button",
                    class: "btn btn-primary",
                    "data-autofocus": "true",
                    disabled: !can_install,
                    onclick: install,
                    BusySpinner { busy: feedback.is_busy() }
                    Icon { name: IconName::Download, class: "me-1" }
                    "Install"
                }
            },
            {feedback.alerts()}
            match &*loaded {
                None => rsx! { Spinner {} },
                Some(Err(reason)) => rsx! {
                    ErrorAlert { action: "load the hub entry", error: reason.clone() }
                },
                Some(Ok(None)) => rsx! {},
                Some(Ok(Some((response, html)))) => rsx! {
                    EntryBody::<R> { response: response.clone(), html: html.clone(), installed: props.installed.clone() }
                },
            }
        }
    }
}

/// Props of [`EntryBody`]
#[derive(Clone, PartialEq, Props)]
struct EntryBodyProps {
    /// The verified entry
    response: HubEntryResponse,
    /// Its description as sanitized HTML from the backend
    html: Option<String>,
    /// Whether the user already has this workflow
    installed: InstalledState,
}

/// The body of the dialog for a loaded entry.
///
/// # Arguments
/// * `response` - the verified entry
/// * `html` - the description rendered by the backend
/// * `installed` - relation to the user's own workflows
#[component]
fn EntryBody<R: IsRouter>(props: EntryBodyProps) -> Element {
    let entry = &props.response.entry;
    let configuration = &entry.export.configuration;
    let (source_kind, source_text, source_link) = match configuration.source() {
        Source::Remote(remote) => (
            "Git repository",
            remote.url().to_string(),
            Some(remote.url().to_string()),
        ),
        Source::NfCore(nf_core) => (
            "nf-core pipeline",
            format!("nf-core/{}", nf_core.pipeline()),
            None,
        ),
        Source::Local(_) | Source::Image(_) => ("Other", String::new(), None),
    };
    let version = entry.version().unwrap_or_default().to_string();
    let parameter_count = configuration.dynamic_parameters().len();
    let contact = configuration.contact_email().unwrap_or_default();
    let contact_name = configuration.contact_name();
    rsx! {
        p { "{entry.summary}" }
        div {
            class: "alert alert-warning",
            role: "note",
            strong { "Runs code written by others. " }
            "Installing copies the settings of this workflow; running it executes the code of the repository below at the version shown. Read the source before you run it."
            if !props.response.official {
                " This hub is not the official one: its workflows are chosen by the administrator of this server."
            }
        }
        match &props.installed {
            InstalledState::NotInstalled => rsx! {},
            InstalledState::Installed { workflow_id } => rsx! {
                div {
                    class: "alert alert-info",
                    role: "status",
                    "You already have this workflow at this version: "
                    Link { to: R::workflow_integration_route(*workflow_id), "open it" }
                    ". Installing again creates a second copy."
                }
            },
            InstalledState::DifferentVersion { workflow_id, installed } => rsx! {
                div {
                    class: "alert alert-info",
                    role: "status",
                    "You have this workflow at "
                    if let Some(installed) = installed {
                        code { "{installed}" }
                    } else {
                        "its default version"
                    }
                    ", the hub lists "
                    code { "{version}" }
                    ". "
                    Link { to: R::workflow_integration_route(*workflow_id), "Open your copy" }
                    ". Installing creates a second copy; updates are never applied automatically."
                }
            },
        }
        dl {
            class: "row",
            dt { class: "col-sm-3", "Engine" }
            dd {
                class: "col-sm-9",
                "{configuration.engine()}"
                if let Some(engine_version) = configuration.engine_version() {
                    " "
                    code { "{engine_version}" }
                }
            }
            dt { class: "col-sm-3", "Source" }
            dd {
                class: "col-sm-9",
                "{source_kind}: "
                if let Some(link) = source_link {
                    a { href: "{link}", target: "_blank", rel: "noopener noreferrer", "{source_text}" }
                } else {
                    code { "{source_text}" }
                }
            }
            dt { class: "col-sm-3", "Version" }
            dd { class: "col-sm-9", code { "{version}" } }
            dt { class: "col-sm-3", "License" }
            dd { class: "col-sm-9", "{entry.license}" }
            dt { class: "col-sm-3", "Maintainers" }
            dd { class: "col-sm-9", "{entry.maintainers.join(\", \")}" }
            dt { class: "col-sm-3", "Contact" }
            dd {
                class: "col-sm-9",
                if let Some(name) = contact_name {
                    "{name} "
                }
                a { href: "mailto:{contact}", "{contact}" }
            }
            dt { class: "col-sm-3", "Inputs" }
            dd { class: "col-sm-9", "{parameter_count} parameter(s) to fill in when you start it" }
        }
        if let Some(html) = &props.html {
            if !html.is_empty() {
                h3 { class: "h6", "Description" }
                MarkdownHtml { html: html.clone() }
            }
        }
    }
}
