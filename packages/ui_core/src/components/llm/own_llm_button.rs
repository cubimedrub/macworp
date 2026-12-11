use dioxus::prelude::*;
use macworp_core::llm::LlmStatusResponse;

use super::key_dialog::KeyDialog;
use crate::{configuration::Configuration, session::Session, storage::IsStorage};

/// Button of the user menu that opens the dialog for the user's own LLM (an API key of a hosted
/// provider or the address of their own server), so it can be set up, changed or removed without
/// a failed run. Shows nothing while the administrator does not allow own LLMs or the offer
/// cannot be read.
#[component]
pub fn OwnLlmButton<S: IsStorage + 'static>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();

    let mut status: Signal<Option<LlmStatusResponse>> = use_signal(|| None);
    let mut dialog_open = use_signal(|| false);

    // A failure leaves the button hidden
    let _status_loader = use_resource(move || async move {
        let Ok(session) = Session::new(storage, config) else {
            return;
        };
        match session.client.llm().status(&session.jwt).await {
            Ok(current) => status.set(Some(current)),
            Err(error) => tracing::debug!("The own LLM setting is not available: {error}"),
        }
    });

    let Some(current) = status().filter(|current| current.allow_user_llms) else {
        return rsx! {};
    };
    let label = if current.own.is_some() {
        "Change my LLM"
    } else {
        "Use my own LLM"
    };

    rsx! {
        button {
            r#type: "button",
            class: "btn btn-sm btn-outline-secondary",
            title: "Your own API key or model server for the AI help",
            onclick: move |_| dialog_open.set(true),
            "{label}"
        }
        KeyDialog::<S> {
            is_open: dialog_open,
            status: current,
            on_close: move |_| dialog_open.set(false),
            on_changed: move |new_status| status.set(Some(new_status)),
        }
    }
}
