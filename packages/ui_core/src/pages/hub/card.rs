use dioxus::prelude::*;
use macworp_core::hub::{HubIndexEntry, HubSourceKind};

/// Props of [`HubCard`]
#[derive(Clone, PartialEq, Props)]
pub struct HubCardProps {
    /// The catalog line to show
    pub entry: HubIndexEntry,
}

/// One workflow of the hub: title, engine, kind of source and pinned version, license, summary,
/// tags and the contact. Contact and tags are text from the hub and shown as text only.
///
/// # Arguments
/// * `entry` - the catalog line
#[component]
pub fn HubCard(props: HubCardProps) -> Element {
    let entry = props.entry;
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
                    class: "small text-body-secondary",
                    "Version "
                    code { "{entry.version}" }
                    " · Questions: "
                    a { href: "mailto:{entry.contact_email}", "{entry.contact_email}" }
                }
            }
        }
    }
}
