use dioxus::prelude::*;

use crate::{
    components::{BusySpinner, ErrorAlert},
    configuration::Configuration,
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

/// Form to create a group; the creator becomes its owner.
#[component]
pub fn New<S: IsStorage + 'static, R: IsRouter + 'static>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let navigator = navigator();

    let mut name = use_signal(String::new);
    let mut description = use_signal(String::new);
    let is_create_disabled = use_memo(move || name.read().trim().is_empty());

    let mut create_action = use_action(move || async move {
        let session = Session::new(storage, config).map_err(dioxus::CapturedError::from_display)?;
        let (name, description) = (name.read().clone(), description.read().clone());
        let group = session
            .client
            .groups()
            .create(&session.jwt, name, description)
            .await
            .map_err(dioxus::CapturedError::from_display)?;
        navigator.push(R::group_route(group.id));
        Ok::<(), dioxus::CapturedError>(())
    });

    rsx! {
        h1 { "New group" }
        match create_action.value() {
            Some(Err(err)) => rsx! {
                ErrorAlert { action: "create the group", error: "{err}" }
            },
            _ => rsx! {}
        }
        // A form, so Enter in the name submits; the description keeps Enter for line breaks
        form {
            onsubmit: move |event| {
                event.prevent_default();
                if !*is_create_disabled.read() {
                    create_action.call();
                }
            },
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "group-name", "Name" }
                input {
                    r#type: "text",
                    class: "form-control",
                    placeholder: "Group name",
                    id: "group-name",
                    autofocus: true,
                    value: "{name}",
                    oninput: move |event| name.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "group-description", "Description" }
                textarea {
                    class: "form-control",
                    placeholder: "Group description",
                    id: "group-description",
                    value: "{description}",
                    oninput: move |event| description.set(event.value()),
                }
            }
            div {
                class: "d-flex justify-content-end",
                button {
                    r#type: "submit",
                    class: "btn btn-primary",
                    disabled: is_create_disabled() || create_action.pending(),
                    BusySpinner { busy: create_action.pending() }
                    "Create"
                }
            }
        }
    }
}
