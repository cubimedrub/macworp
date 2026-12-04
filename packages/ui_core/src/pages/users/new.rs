use dioxus::prelude::*;
use macworp_core::requests::NewUserRequest;

use crate::{
    components::{BusySpinner, ErrorAlert},
    configuration::Configuration,
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

/// Form to create a local user; for administrators.
#[component]
pub fn New<S: IsStorage + 'static, R: IsRouter + 'static>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let navigator = navigator();

    let mut username = use_signal(String::new);
    let mut firstname = use_signal(String::new);
    let mut lastname = use_signal(String::new);
    let mut email = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut is_admin = use_signal(|| false);
    let is_create_disabled = use_memo(move || {
        [username, firstname, lastname, email, password]
            .iter()
            .any(|field| field.read().trim().is_empty())
    });

    let mut create_action = use_action(move || async move {
        let session = Session::new(storage, config).map_err(dioxus::CapturedError::from_display)?;
        let request = NewUserRequest {
            username: username.read().trim().to_string(),
            firstname: firstname.read().trim().to_string(),
            lastname: lastname.read().trim().to_string(),
            email: email.read().trim().to_string(),
            is_admin: is_admin(),
            password: password.read().clone(),
        };
        let user = session
            .client
            .users()
            .create(&session.jwt, &request)
            .await
            .map_err(dioxus::CapturedError::from_display)?;
        navigator.push(R::user_route(user.id));
        Ok::<(), dioxus::CapturedError>(())
    });

    rsx! {
        h1 { "New user" }
        match create_action.value() {
            Some(Err(err)) => rsx! {
                ErrorAlert { action: "create the user", error: "{err}" }
            },
            _ => rsx! {}
        }
        form {
            onsubmit: move |event| {
                event.prevent_default();
                if !*is_create_disabled.read() {
                    create_action.call();
                }
            },
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "new-user-username", "Username" }
                input {
                    r#type: "text",
                    class: "form-control",
                    id: "new-user-username",
                    autofocus: true,
                    autocomplete: "off",
                    value: "{username}",
                    oninput: move |event| username.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "new-user-firstname", "First name" }
                input {
                    r#type: "text",
                    class: "form-control",
                    id: "new-user-firstname",
                    value: "{firstname}",
                    oninput: move |event| firstname.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "new-user-lastname", "Last name" }
                input {
                    r#type: "text",
                    class: "form-control",
                    id: "new-user-lastname",
                    value: "{lastname}",
                    oninput: move |event| lastname.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "new-user-email", "Email" }
                input {
                    r#type: "email",
                    class: "form-control",
                    id: "new-user-email",
                    value: "{email}",
                    oninput: move |event| email.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label { class: "input-group-text", r#for: "new-user-password", "Password" }
                input {
                    r#type: "password",
                    class: "form-control",
                    id: "new-user-password",
                    autocomplete: "new-password",
                    value: "{password}",
                    oninput: move |event| password.set(event.value()),
                }
            }
            div {
                class: "form-check mb-3",
                input {
                    r#type: "checkbox",
                    class: "form-check-input",
                    id: "new-user-is-admin",
                    checked: is_admin(),
                    onchange: move |event| is_admin.set(event.checked()),
                }
                label { class: "form-check-label", r#for: "new-user-is-admin", "Administrator" }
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
