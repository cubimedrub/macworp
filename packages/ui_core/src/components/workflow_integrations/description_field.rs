use dioxus::prelude::*;

use crate::{
    client::Client,
    components::{MarkdownHtml, Spinner},
    configuration::Configuration,
    storage::IsStorage,
};

/// Properties of `DescriptionField`.
#[derive(Props, Clone, PartialEq)]
pub struct DescriptionFieldProps {
    /// Current Markdown text
    pub value: String,
    /// Called with the new text on every edit
    pub on_change: EventHandler<String>,
}

/// Editor of a workflow description: a text area for Markdown with a switch to a preview that the
/// backend renders (the same renderer and sanitizing as the saved description), so what the author
/// sees is what users get. The preview is requested only while it is shown.
#[component]
pub fn DescriptionField<S: IsStorage + 'static>(props: DescriptionFieldProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let configuration = use_context::<Signal<Configuration>>();
    let mut is_preview = use_signal(|| false);

    let value = props.value.clone();
    let preview = use_resource(move || {
        let value = value.clone();
        async move {
            if !is_preview() {
                return Ok(String::new());
            }
            let jwt = storage
                .read()
                .jwt()
                .ok()
                .flatten()
                .ok_or_else(|| "Not logged in".to_string())?;
            let configuration = configuration.read().clone();
            Client::new(
                configuration.base_url().to_string(),
                configuration.timeout(),
            )
            .workflow_integrations()
            .preview_description(&jwt, value)
            .await
            .map_err(|error| error.to_string())
        }
    });

    rsx! {
        div { class: "mb-3",
            div { class: "d-flex justify-content-between align-items-center mb-1",
                label {
                    class: "form-label mb-0",
                    r#for: "workflow-integration-description",
                    "Description"
                }
                div { class: "btn-group btn-group-sm", role: "group", aria_label: "Description view",
                    button {
                        r#type: "button",
                        class: if is_preview() { "btn btn-outline-primary" } else { "btn btn-primary" },
                        aria_pressed: "{!is_preview()}",
                        onclick: move |_| is_preview.set(false),
                        "Edit"
                    }
                    button {
                        r#type: "button",
                        class: if is_preview() { "btn btn-primary" } else { "btn btn-outline-primary" },
                        aria_pressed: "{is_preview()}",
                        onclick: move |_| is_preview.set(true),
                        "Preview"
                    }
                }
            }
            if is_preview() {
                div { class: "card",
                    div { class: "card-body",
                        match &*preview.read() {
                            None => rsx! {
                                Spinner {}
                            },
                            Some(Err(error)) => rsx! {
                                div { class: "alert alert-danger mb-0", "{error}" }
                            },
                            Some(Ok(html)) if html.is_empty() => rsx! {
                                p { class: "text-muted mb-0", "Nothing to show." }
                            },
                            Some(Ok(html)) => rsx! {
                                MarkdownHtml { html: html.clone() }
                            },
                        }
                    }
                }
            } else {
                textarea {
                    class: "form-control",
                    id: "workflow-integration-description",
                    rows: "6",
                    placeholder: "Describe the workflow",
                    aria_describedby: "workflow-integration-description-hint",
                    value: "{props.value}",
                    oninput: move |event| props.on_change.call(event.value()),
                }
                div {
                    class: "form-text",
                    id: "workflow-integration-description-hint",
                    "Markdown is supported (headings, lists, tables, links, code, images). Images must use an https address, e.g. ![logo](https://example.org/logo.png); the viewer's browser loads them from that host. Raw HTML is removed. Up to 20 KiB."
                }
            }
        }
    }
}
