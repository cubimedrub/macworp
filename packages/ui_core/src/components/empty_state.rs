use dioxus::prelude::*;

/// Props of [`EmptyState`]
#[derive(Clone, PartialEq, Props)]
pub struct EmptyStateProps {
    /// What is missing and why, for example "No projects yet."
    pub text: String,
    /// What the user can do about it, for example the create button; omitted when empty
    #[props(default)]
    pub children: Element,
}

/// The text shown instead of an empty list, with an optional action below it, so an empty page
/// never looks like one that failed to load.
///
/// # Arguments
/// * `text` - what is missing
/// * `children` - the action the user can take, if any
#[component]
pub fn EmptyState(props: EmptyStateProps) -> Element {
    rsx! {
        div {
            class: "text-center text-body-secondary my-5",
            p { class: "mb-3", "{props.text}" }
            {props.children}
        }
    }
}
