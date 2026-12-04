use crate::components::icon::{DoubleClickMark, Icon, IconName};
use dioxus::prelude::*;
use macworp_core::responses::{GroupResponse, UserSummaryResponse};

use crate::{
    components::{use_feedback, BusySpinner, ConfirmationDialog, OwnerlessBadge, Spinner},
    configuration::Configuration,
    router::IsRouter,
    session::Session,
    storage::IsStorage,
};

#[derive(Clone, PartialEq, Props)]
pub struct EditProps {
    /// Id of the group
    pub id: i64,
}

/// A group with its members. Members see it read-only; the owner can rename it, add and remove
/// members and delete it.
#[component]
pub fn Edit<S: IsStorage + 'static, R: IsRouter + 'static>(props: EditProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let navigator = navigator();

    let mut is_delete_dialog_open = use_signal(|| false);
    let mut feedback = use_feedback();
    let mut name = use_signal(String::new);
    let mut description = use_signal(String::new);
    let mut member_query = use_signal(String::new);

    let mut group: Resource<Result<GroupResponse, String>> = use_resource(move || async move {
        let session = Session::new(storage, config)?;
        let group = session
            .client
            .groups()
            .group(&session.jwt, props.id)
            .await
            .map_err(|e| e.to_string())?;
        name.set(group.name.clone());
        description.set(group.description.clone());
        Ok(group)
    });

    let found_users: Resource<Vec<UserSummaryResponse>> = use_resource(move || async move {
        let query = member_query();
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }
        let Ok(session) = Session::new(storage, config) else {
            return Vec::new();
        };
        session
            .client
            .users()
            .search(&session.jwt, query.trim())
            .await
            .unwrap_or_default()
    });

    let save = move || {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let (name, description) = (name.read().clone(), description.read().clone());
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .groups()
                    .update(&session.jwt, props.id, name, description)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("save the group", work).await.is_some() {
                feedback.succeeded("Saved.");
                group.restart();
            }
        });
    };

    let mut delete = move |_| {
        is_delete_dialog_open.set(false);
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .groups()
                    .delete(&session.jwt, props.id)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("delete the group", work).await.is_some() {
                navigator.push(R::group_index_route());
            }
        });
    };

    let add_member = move |user_id: i64| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .groups()
                    .add_member(&session.jwt, props.id, user_id)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("add the member", work).await.is_some() {
                member_query.set(String::new());
                group.restart();
            }
        });
    };

    let remove_member = move |user_id: i64| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .groups()
                    .remove_member(&session.jwt, props.id, user_id)
                    .await
                    .map_err(|e| e.to_string())
            };
            if feedback.run("remove the member", work).await.is_some() {
                group.restart();
            }
        });
    };

    rsx! {
        ConfirmationDialog {
            is_open: is_delete_dialog_open,
            title: "Delete group".to_string(),
            body: "Are you sure you want to delete this group? Everything shared with it stops being accessible through it. This action cannot be undone.".to_string(),
            confirmation_button_label: "Delete".to_string(),
            confirmation_callback: Callback::new(move |_| delete(())),
            cancel_callback: Callback::new(move |_| is_delete_dialog_open.set(false)),
        }
        {feedback.alerts()}
        match &*group.read() {
            Some(Ok(group)) => {
                let is_owner = group.is_owner;
                let members = group.members.clone();
                let owner_username = group.owner_username.clone();
                rsx! {
                    div {
                        class: "d-flex flex-row justify-content-between mb-3",
                        h1 {
                            class: "mb-0",
                            "{group.name}"
                            if group.ownerless {
                                OwnerlessBadge {}
                            }
                        }
                        if is_owner {
                            div {
                                class: "d-flex flex-row flex-wrap gap-2",
                                button {
                                    r#type: "submit",
                                    form: "edit-group-form",
                                    class: "btn btn-sm btn-outline-primary",
                                    title: "Save group",
                                    disabled: feedback.is_busy(),
                                    BusySpinner { busy: feedback.is_busy() }
                                    if !feedback.is_busy() {
                                        Icon { name: IconName::Save, class: "me-1" }
                                    }
                                    "Save"
                                }
                                button {
                                    class: "btn btn-sm btn-outline-danger",
                                    title: "Delete group",
                                    onclick: move |_| is_delete_dialog_open.set(true),
                                    Icon { name: IconName::Trash, class: "me-1" }
                                    "Delete"
                                }
                            }
                        }
                    }
                    p { class: "text-muted", "Owner: {owner_username}" }
                    if !is_owner {
                        div {
                            class: "alert alert-info",
                            role: "status",
                            "You are a member of this group. Only its owner can change it."
                        }
                    }
                    form {
                        id: "edit-group-form",
                        onsubmit: move |event| {
                            event.prevent_default();
                            if is_owner && !name.read().trim().is_empty() {
                                save();
                            }
                        },
                        div {
                            class: "input-group mb-3",
                            label { class: "input-group-text", r#for: "edit-group-name", "Name" }
                            input {
                                r#type: "text",
                                id: "edit-group-name",
                                class: "form-control",
                                readonly: !is_owner,
                                value: "{name}",
                                oninput: move |event| name.set(event.value()),
                            }
                        }
                        div {
                            class: "input-group mb-3",
                            label { class: "input-group-text", r#for: "edit-group-description", "Description" }
                            textarea {
                                id: "edit-group-description",
                                class: "form-control",
                                readonly: !is_owner,
                                value: "{description}",
                                oninput: move |event| description.set(event.value()),
                            }
                        }
                    }
                    h2 { "Members" }
                    ul {
                        class: "list-group mb-3",
                        for member in members {
                            li {
                                class: "list-group-item d-flex align-items-center",
                                span { class: "flex-fill", "{member.username}" }
                                if is_owner && member.username != owner_username {
                                    button {
                                        class: "btn btn-sm btn-outline-danger",
                                        title: "Double-click to remove member",
                                        aria_label: "Remove member (double-click)",
                                        ondoubleclick: move |_| remove_member(member.id),
                                        Icon { name: IconName::Xmark }
                                        DoubleClickMark {}
                                    }
                                }
                            }
                        }
                    }
                    if is_owner {
                        input {
                            class: "form-control form-control-sm",
                            placeholder: "Add member: search username (min. 2 characters)",
                            value: "{member_query}",
                            oninput: move |evt| member_query.set(evt.value()),
                        }
                        ul {
                            class: "list-group",
                            for user in found_users.read().clone().unwrap_or_default() {
                                button {
                                    class: "list-group-item list-group-item-action py-1",
                                    onclick: move |_| add_member(user.id),
                                    "{user.username}"
                                }
                            }
                        }
                    }
                }
            },
            Some(Err(err)) => rsx! {
                div { class: "alert alert-danger", role: "alert", ondoubleclick: move |_| group.restart(), "{err}" }
            },
            None => rsx! { Spinner {} },
        }
    }
}
