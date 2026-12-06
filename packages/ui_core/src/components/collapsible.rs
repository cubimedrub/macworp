use dioxus::prelude::*;

use super::icon::{Icon, IconName};

/// A folded card with a title: a real button as header (keyboard operable, `aria-expanded`),
/// a chevron showing the state, an optional badge while folded (what is inside, or how much is
/// set), and the content below once opened. Starts folded.
///
/// # Arguments
/// * `title` - text of the header
/// * `summary` - badge shown while the card is folded, e.g. "2 option(s)"; `None` shows none
/// * `children` - content of the card body
#[component]
pub fn Collapsible(
    title: String,
    #[props(default)] summary: Option<String>,
    children: Element,
) -> Element {
    let mut collapsed = use_signal(|| true);
    rsx! {
        div {
            class: "card mb-3",
            button {
                r#type: "button",
                class: "card-header d-flex align-items-center w-100 text-start border-0",
                aria_expanded: "{!collapsed()}",
                onclick: move |_| collapsed.toggle(),
                Icon { name: if collapsed() { IconName::ChevronRight } else { IconName::ChevronDown }, class: "me-2" }
                strong { class: "me-auto", "{title}" }
                if collapsed() {
                    if let Some(summary) = &summary {
                        span { class: "badge text-bg-secondary", "{summary}" }
                    }
                }
            }
            if !collapsed() {
                div { class: "card-body", {children} }
            }
        }
    }
}
