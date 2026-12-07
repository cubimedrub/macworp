use dioxus::prelude::*;
use macworp_core::hub::{HubIndexEntry, HubSourceKind, InstalledState};

use crate::components::icon::{Icon, IconName};

/// Props of [`HubCard`]
#[derive(Clone, PartialEq, Props)]
pub struct HubCardProps {
    /// The catalog line to show
    pub entry: HubIndexEntry,
    /// How the entry relates to the user's own workflows
    pub installed: InstalledState,
    /// Called with the entry id when the user wants to see the details and install it
    pub on_open: Callback<String>,
}

/// One workflow of the hub: title, engine, kind of source and pinned version, license, summary,
/// tags and the contact, a badge when the user already has the workflow, and a button that opens
/// the details. Contact and tags are text from the hub and shown as text only.
///
/// # Arguments
/// * `entry` - the catalog line
/// * `installed` - relation to the user's own workflows
/// * `on_open` - called with the entry id to open the details
#[component]
pub fn HubCard(props: HubCardProps) -> Element {
    let entry = props.entry;
    let id = entry.id.clone();
    let source = match entry.source_kind {
        HubSourceKind::Remote => "Git repository",
        HubSourceKind::NfCore => "nf-core",
    };
    rsx! {
        div {
            class: "card",
            div {
                class: "card-body",
                div {
                    class: "d-flex flex-wrap justify-content-between align-items-start gap-2",
                    h2 { class: "h5 card-title mb-1", "{entry.title}" }
                    div {
                        class: "d-flex flex-wrap gap-1",
                        span { class: "badge text-bg-primary", "{entry.engine}" }
                        span { class: "badge text-bg-secondary", "{source}" }
                        span { class: "badge text-bg-light", "{entry.license}" }
                        match &props.installed {
                            InstalledState::NotInstalled => rsx! {},
                            InstalledState::Installed { .. } => rsx! {
                                span { class: "badge text-bg-success", "installed" }
                            },
                            InstalledState::DifferentVersion { .. } => rsx! {
                                span {
                                    class: "badge text-bg-warning",
                                    title: "You have this workflow at another version than the hub lists",
                                    "other version installed"
                                }
                            },
                        }
                    }
                }
                p { class: "card-text mb-2", "{entry.summary}" }
                div {
                    class: "d-flex flex-wrap gap-1 mb-2",
                    for tag in entry.tags.iter() {
                        span { key: "{tag}", class: "badge text-bg-light", "{tag}" }
                    }
                }
                div {
                    class: "d-flex flex-wrap justify-content-between align-items-center gap-2",
                    div {
                        class: "small text-body-secondary",
                        "Version "
                        code { "{entry.version}" }
                        " · Questions: "
                        a { href: "mailto:{entry.contact_email}", "{entry.contact_email}" }
                    }
                    button {
                        r#type: "button",
                        class: "btn btn-sm btn-primary",
                        title: "Show the details and install {entry.title}",
                        onclick: move |_| props.on_open.call(id.clone()),
                        Icon { name: IconName::Eye, class: "me-1" }
                        "Details and install"
                    }
                }
            }
        }
    }
}
