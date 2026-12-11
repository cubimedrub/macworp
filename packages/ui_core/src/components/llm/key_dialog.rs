use dioxus::prelude::*;
use macworp_core::llm::{LlmStatusResponse, ProviderKind, SetOwnProviderRequest};
use strum::IntoEnumIterator;

use crate::{
    components::{use_feedback, BusySpinner, Modal, ModalSize},
    configuration::Configuration,
    session::Session,
    storage::IsStorage,
};

/// Properties of [`KeyDialog`].
#[derive(Clone, PartialEq, Props)]
pub struct KeyDialogProps {
    /// Whether the dialog is shown
    pub is_open: ReadSignal<bool>,
    /// What the server offers the user now (the stored provider is shown from it)
    pub status: LlmStatusResponse,
    /// Called when the user closes the dialog
    pub on_close: Callback<()>,
    /// Called after the key was saved or removed, with the new status
    pub on_changed: Callback<LlmStatusResponse>,
}

/// The providers a user may choose: all of them while the administrator allows own LLMs, none
/// otherwise.
///
/// # Arguments
/// * `status` - what the server offers the user
fn offered_kinds(status: &LlmStatusResponse) -> Vec<ProviderKind> {
    ProviderKind::iter()
        .filter(|_| status.allow_user_llms)
        .collect()
}

/// Dialog where a user stores their own provider: an API key for a hosted provider, or the
/// address of their own model server (Ollama, llama.cpp, another OpenAI-compatible server). The
/// key is sent to the server once, kept there encrypted and never shown again; only its last
/// characters are. The address is not a secret and is shown again.
///
/// # Arguments
/// * `is_open` - whether the dialog is shown
/// * `status` - the current offer of the server, including the stored provider
/// * `on_close` - called when the dialog is closed
/// * `on_changed` - called with the new status after saving or removing
#[component]
pub fn KeyDialog<S: IsStorage + 'static>(props: KeyDialogProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let mut feedback = use_feedback();

    let own = props.status.own.clone();
    let kinds = offered_kinds(&props.status);
    let first_kind = kinds.first().copied().unwrap_or(ProviderKind::OpenAi);
    let mut kind = use_signal(|| own.as_ref().map_or(first_kind, |own| own.kind));
    let mut base_url = use_signal(|| {
        own.as_ref()
            .map(|own| own.base_url.clone())
            .unwrap_or_default()
    });
    let mut model = use_signal(|| {
        own.as_ref()
            .map(|own| own.model.clone())
            .unwrap_or_default()
    });
    let mut api_key = use_signal(String::new);

    // A hosted provider needs a key; an own server an address and may do without a key
    let hosted = kind().has_fixed_endpoint();
    let can_save = !feedback.is_busy()
        && !model().trim().is_empty()
        && if hosted {
            !api_key().trim().is_empty()
        } else {
            !base_url().trim().is_empty()
        };

    let save = move || {
        if !can_save {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                let request = SetOwnProviderRequest {
                    kind: kind(),
                    model: model().trim().to_string(),
                    api_key: api_key().trim().to_string(),
                    base_url: if kind().has_fixed_endpoint() {
                        String::new()
                    } else {
                        base_url().trim().to_string()
                    },
                };
                session
                    .client
                    .llm()
                    .set_own(&session.jwt, &request)
                    .await
                    .map_err(|e| e.to_string())
            };
            if let Some(status) = feedback.run("save the provider", work).await {
                // The key must not stay in the page
                api_key.set(String::new());
                props.on_changed.call(status);
                props.on_close.call(());
            }
        });
    };

    let remove = move |_| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .llm()
                    .remove_own(&session.jwt)
                    .await
                    .map_err(|e| e.to_string())
            };
            if let Some(status) = feedback.run("remove the provider", work).await {
                props.on_changed.call(status);
                props.on_close.call(());
            }
        });
    };

    rsx! {
        Modal {
            is_open: props.is_open,
            on_close: move |_| {
                api_key.set(String::new());
                feedback.clear();
                props.on_close.call(());
            },
            size: ModalSize::Md,
            title: rsx! { "Your own provider for the AI help" },
            footer: rsx! {
                if let Some(own) = props.status.own.as_ref() {
                    button {
                        r#type: "button",
                        class: "btn btn-outline-danger me-auto",
                        title: "Delete the stored provider and key from the server",
                        disabled: feedback.is_busy(),
                        onclick: remove,
                        "Remove ({own.kind.label()})"
                    }
                }
                button {
                    r#type: "button",
                    class: "btn btn-secondary",
                    onclick: move |_| {
                        api_key.set(String::new());
                        feedback.clear();
                        props.on_close.call(());
                    },
                    "Cancel"
                }
                button {
                    r#type: "submit",
                    form: "llm-key-form",
                    class: "btn btn-primary",
                    disabled: !can_save,
                    BusySpinner { busy: feedback.is_busy() }
                    "Save"
                }
            },
            {feedback.alerts()}
            p { class: "text-muted",
                "The AI help sends the end of a failed run's log to the provider you choose here. \
                 Your key is stored encrypted on this server and is never shown again."
            }
            if !hosted {
                p { class: "text-muted",
                    "This server connects to your model's address, so it must be reachable from the \
                     server (not only from your computer) and speak the OpenAI API, as Ollama and \
                     llama.cpp do. Addresses in networks the administrator blocked are refused."
                }
            }
            if let Some(own) = props.status.own.as_ref() {
                p {
                    "Stored: "
                    strong { "{own.kind.label()}" }
                    if !own.destination.is_empty() && own.destination != own.kind.label() {
                        " at "
                        code { "{own.destination}" }
                    }
                    if !own.key_hint.is_empty() {
                        " ending in "
                        code { "{own.key_hint}" }
                    }
                    ". Saving replaces it."
                }
            }
            form {
                id: "llm-key-form",
                onsubmit: move |event| {
                    event.prevent_default();
                    save();
                },
                div { class: "mb-3",
                    label { class: "form-label", r#for: "llm-key-kind", "Provider" }
                    select {
                        id: "llm-key-kind",
                        class: "form-select",
                        "data-autofocus": "true",
                        value: "{kind()}",
                        onchange: move |event| {
                            if let Ok(chosen) = event.value().parse::<ProviderKind>() {
                                kind.set(chosen);
                            }
                        },
                        for option in kinds.clone() {
                            option { value: "{option}", selected: option == kind(), "{option.label()}" }
                        }
                    }
                }
                div { class: "mb-3",
                    label { class: "form-label", r#for: "llm-key-model", "Model" }
                    input {
                        id: "llm-key-model",
                        class: "form-control",
                        r#type: "text",
                        autocomplete: "off",
                        placeholder: "Model name as the provider writes it",
                        value: "{model()}",
                        oninput: move |event| model.set(event.value()),
                    }
                }
                if !hosted {
                    div { class: "mb-3",
                        label { class: "form-label", r#for: "llm-key-url", "Address of your server" }
                        input {
                            id: "llm-key-url",
                            class: "form-control",
                            r#type: "url",
                            autocomplete: "off",
                            placeholder: "http://host:11434 or https://llm.example.org/v1/",
                            value: "{base_url()}",
                            oninput: move |event| base_url.set(event.value()),
                        }
                    }
                }
                div { class: "mb-3",
                    label { class: "form-label", r#for: "llm-key-secret",
                        if hosted { "API key" } else { "API key (only if your server asks for one)" }
                    }
                    input {
                        id: "llm-key-secret",
                        class: "form-control",
                        r#type: "password",
                        autocomplete: "off",
                        value: "{api_key()}",
                        oninput: move |event| api_key.set(event.value()),
                    }
                }
            }
        }
    }
}
