use crate::components::icon::{Icon, IconName};
use dioxus::prelude::*;
use macworp_core::{
    requests::{ResetPasswordRequest, UpdateUserRequest},
    responses::UserResponse,
};

use crate::{
    components::{use_feedback, AccountDeletionRules, BusySpinner, ConfirmationDialog, Spinner},
    configuration::Configuration,
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

#[derive(Clone, PartialEq, Props)]
pub struct EditProps {
    /// Id of the user
    pub id: i64,
}

/// A user for administrators: change names, email and admin flag, reset the password, block or
/// unblock the account and delete it.
#[component]
pub fn Edit<S: IsStorage + 'static, R: IsRouter + 'static>(props: EditProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let navigator = navigator();

    let mut is_delete_dialog_open = use_signal(|| false);
    let mut feedback = use_feedback();
    let mut firstname = use_signal(String::new);
    let mut lastname = use_signal(String::new);
    let mut email = use_signal(String::new);
    let mut is_admin = use_signal(|| false);
    let mut new_password = use_signal(String::new);

    let mut user: Resource<Result<UserResponse, String>> = use_resource(move || async move {
        let session = Session::new(storage, config)?;
        // There is no single-user endpoint, the list filtered by id is the source
        let user = session
            .client
            .users()
            .index(&session.jwt, "")
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|user| user.id == props.id)
            .ok_or_else(|| "User not found".to_string())?;
        firstname.set(user.firstname.clone());
        lastname.set(user.lastname.clone());
        email.set(user.email.clone());
        is_admin.set(user.is_admin);
        Ok(user)
    });

    let save = move || {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let request = UpdateUserRequest {
                firstname: firstname.read().trim().to_string(),
                lastname: lastname.read().trim().to_string(),
                email: email.read().trim().to_string(),
                is_admin: is_admin(),
            };
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .users()
                    .update(&session.jwt, props.id, &request)
                    .await
                    .map_err(|e| e.to_string())
                    .map(|_| ())
            };
            if feedback.run("save the user", work).await.is_some() {
                feedback.succeeded("Saved.");
                user.restart();
            }
        });
    };

    let reset_password = move || {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let request = ResetPasswordRequest {
                password: new_password.read().clone(),
            };
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .users()
                    .reset_password(&session.jwt, props.id, &request)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("reset the password", work).await.is_some() {
                feedback.succeeded("Password set.");
                new_password.set(String::new());
            }
        });
    };

    let set_disabled = move |disabled: bool| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                let users = session.client.users();
                if disabled {
                    users.disable(&session.jwt, props.id).await
                } else {
                    users.enable(&session.jwt, props.id).await
                }
                .map_err(|e| e.to_string())
                .map(|_| ())
            };
            let action = if disabled {
                "disable the user"
            } else {
                "enable the user"
            };
            if feedback.run(action, work).await.is_some() {
                feedback.succeeded(if disabled {
                    "User disabled."
                } else {
                    "User enabled."
                });
                user.restart();
            }
        });
    };

    let delete = move |_| {
        is_delete_dialog_open.set(false);
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .users()
                    .delete(&session.jwt, props.id)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("delete the user", work).await.is_some() {
                navigator.push(R::user_index_route());
            }
        });
    };

    rsx! {
        ConfirmationDialog {
            is_open: is_delete_dialog_open,
            title: "Delete user".to_string(),
            confirmation_button_label: "Delete".to_string(),
            confirmation_callback: Callback::new(delete),
            cancel_callback: Callback::new(move |_| is_delete_dialog_open.set(false)),
            AccountDeletionRules {}
        }
        {feedback.alerts()}
        match &*user.read() {
            Some(Ok(loaded)) => {
                let disabled = loaded.disabled;
                rsx! {
                    div {
                        class: "d-flex flex-row justify-content-between mb-3",
                        h1 {
                            class: "mb-0",
                            "{loaded.username}"
                            if disabled {
                                span { class: "badge text-bg-secondary ms-2 fs-6", "status: disabled" }
                            }
                        }
                        div {
                            class: "d-flex flex-row flex-wrap gap-2",
                            button {
                                r#type: "submit",
                                form: "edit-user-form",
                                class: "btn btn-sm btn-outline-primary",
                                title: "Save user",
                                disabled: feedback.is_busy(),
                                BusySpinner { busy: feedback.is_busy() }
                                if !feedback.is_busy() {
                                    Icon { name: IconName::Save, class: "me-1" }
                                }
                                "Save"
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                onclick: move |_| set_disabled(!disabled),
                                if disabled {
                                    Icon { name: IconName::LockOpen, class: "me-1" }
                                    "Enable"
                                } else {
                                    Icon { name: IconName::Ban, class: "me-1" }
                                    "Disable"
                                }
                            }
                            button {
                                class: "btn btn-sm btn-outline-danger",
                                title: "Delete user",
                                onclick: move |_| is_delete_dialog_open.set(true),
                                Icon { name: IconName::Trash, class: "me-1" }
                                "Delete"
                            }
                        }
                    }
                    form {
                        id: "edit-user-form",
                        onsubmit: move |event| {
                            event.prevent_default();
                            save();
                        },
                        div {
                            class: "input-group mb-3",
                            label { class: "input-group-text", r#for: "edit-user-firstname", "First name" }
                            input {
                                r#type: "text",
                                class: "form-control",
                                id: "edit-user-firstname",
                                value: "{firstname}",
                                oninput: move |event| firstname.set(event.value()),
                            }
                        }
                        div {
                            class: "input-group mb-3",
                            label { class: "input-group-text", r#for: "edit-user-lastname", "Last name" }
                            input {
                                r#type: "text",
                                class: "form-control",
                                id: "edit-user-lastname",
                                value: "{lastname}",
                                oninput: move |event| lastname.set(event.value()),
                            }
                        }
                        div {
                            class: "input-group mb-3",
                            label { class: "input-group-text", r#for: "edit-user-email", "Email" }
                            input {
                                r#type: "email",
                                class: "form-control",
                                id: "edit-user-email",
                                value: "{email}",
                                oninput: move |event| email.set(event.value()),
                            }
                        }
                        div {
                            class: "form-check mb-4",
                            input {
                                r#type: "checkbox",
                                class: "form-check-input",
                                id: "edit-user-is-admin",
                                checked: is_admin(),
                                onchange: move |event| is_admin.set(event.checked()),
                            }
                            label { class: "form-check-label", r#for: "edit-user-is-admin", "Administrator" }
                        }
                    }
                    h2 { "Reset password" }
                    form {
                        onsubmit: move |event| {
                            event.prevent_default();
                            if !new_password.read().is_empty() {
                                reset_password();
                            }
                        },
                        div {
                            class: "input-group mb-3",
                            input {
                                r#type: "password",
                                class: "form-control",
                                id: "edit-user-new-password",
                                aria_label: "New password",
                                placeholder: "New password",
                                autocomplete: "new-password",
                                value: "{new_password}",
                                oninput: move |event| new_password.set(event.value()),
                            }
                            button {
                                r#type: "submit",
                                class: "btn btn-outline-primary",
                                disabled: new_password.read().is_empty(),
                                "Set password"
                            }
                        }
                    }
                }
            },
            Some(Err(err)) => rsx! {
                div { class: "alert alert-danger", role: "alert", ondoubleclick: move |_| user.restart(), "{err}" }
            },
            None => rsx! { Spinner {} },
        }
    }
}
