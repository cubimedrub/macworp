use dioxus::{logger::tracing, prelude::*};

use macworp_ui_core::{
    client::Client,
    components::{BrandLogo, BusySpinner, ErrorAlert, SponsorLogos},
    configuration::Configuration,
    storage::IsStorage,
};
use thiserror::Error;

use crate::{router::Router, storage::Storage};

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Login(#[from] macworp_ui_core::client::Error),
    #[error("{0}")]
    Storage(<Storage as IsStorage>::Error),
}

#[component]
pub fn LocalLogin() -> Element {
    let config = use_context::<Signal<Configuration>>();
    let mut storage = use_context::<Signal<Storage>>();

    let mut username = use_signal(String::new);
    let mut password = use_signal(String::new);

    let is_login_button_disabled =
        use_memo(move || username.read().is_empty() || password.read().is_empty());

    let mut login = use_action(move || async move {
        let username = username.read().clone();
        let password = password.read().clone();

        if username.is_empty() || password.is_empty() {
            return Ok::<(), Error>(());
        }

        let config = config.read().clone();

        let jwt = Client::new(config.base_url().to_string(), config.timeout())
            .login()
            .local_login(username, password)
            .await
            .map_err(Error::Login)?;

        tracing::info!("Successfully logged in, received JWT: {}", jwt);

        tracing::info!("Storing JWT in storage");

        storage.write().set_jwt(Some(jwt)).map_err(Error::Storage)?;

        tracing::info!("JWT stored successfully, navigating to project index");

        let nav = navigator();
        nav.push(Router::ProjectIndex);

        Ok(())
    });

    rsx! {
        div { class: "text-center my-4",
            BrandLogo { height: 72 }
        }
        h1 { class: "text-center",
            "Login"
        }
        match login.value() {
            Some(Err(err)) => rsx! {
                ErrorAlert { action: "log in", error: "{err}" }
            },
            _ => rsx! {}
        }
        form {
            onsubmit: move |event| {
                event.prevent_default();
                if !is_login_button_disabled() {
                    login.call();
                }
            },
            div {
                class: "input-group mb-3",
                label {
                    class: "input-group-text",
                    r#for: "username",
                    "Username"
                }
                input {
                    r#type: "text",
                    id: "username",
                    name: "username",
                    class: "form-control",
                    placeholder: "Username",
                    autocomplete: "username",
                    autofocus: true,
                    value: "{username}",
                    oninput: move |event| username.set(event.value()),
                }
            }
            div {
                class: "input-group mb-3",
                label {
                    class: "input-group-text",
                    r#for: "password",
                    "Password"
                }
                input {
                    r#type: "password",
                    id: "password",
                    name: "password",
                    class: "form-control",
                    placeholder: "Password",
                    autocomplete: "current-password",
                    value: "{password}",
                    oninput: move |event| password.set(event.value()),
                }
            }
            div {
                class: "d-flex justify-content-end",
                button {
                    r#type: "submit",
                    class: "btn btn-primary",
                    disabled: is_login_button_disabled() || login.pending(),
                    BusySpinner { busy: login.pending() }
                    "Log in"
                }
            }
        }
        SponsorLogos {}
    }
}
