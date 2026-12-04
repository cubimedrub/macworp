use dioxus::prelude::*;

use crate::components::modal::{Modal, ModalSize};

#[derive(Clone, PartialEq, Props)]
pub struct ConfirmationDialogProps {
    pub title: String,
    /// Plain text of the dialog, omitted when empty
    #[props(default)]
    pub body: String,
    /// Additional content below the body, e.g. a list of consequences
    #[props(default)]
    pub children: Element,
    pub confirmation_button_label: String,
    pub confirmation_callback: Callback<(), ()>,
    pub is_open: ReadSignal<bool>,
    pub cancel_callback: Callback<(), ()>,
}

/// Confirmation dialog for securing deletions etc. Small [`Modal`]: Escape, the × button and a
/// click on the dimmed area cancel, the focus starts on "Cancel" and Enter does not confirm, so
/// a delete needs a deliberate click on the danger button.
///
/// # Arguments
/// * `title` - The title of the dialog
/// * `body` - The body of the dialog
/// * `children` - Additional content below the body
/// * `confirmation_button_label` - The label of the confirmation button
/// * `confirmation_callback` - The callback to call when the confirmation button is clicked
/// * `is_open` - A signal that indicates whether the dialog is open or not
/// * `cancel_callback` - The callback to call when the dialog is cancelled
///
#[component]
pub fn ConfirmationDialog(props: ConfirmationDialogProps) -> Element {
    rsx! {
        Modal {
            is_open: props.is_open,
            on_close: props.cancel_callback,
            size: ModalSize::Sm,
            title: rsx! { "{props.title}" },
            footer: rsx! {
                button {
                    r#type: "button",
                    class: "btn btn-secondary",
                    "data-autofocus": "true",
                    onclick: move |_| props.cancel_callback.call(()),
                    "Cancel"
                }
                button {
                    r#type: "button",
                    class: "btn btn-danger",
                    onclick: move |_| props.confirmation_callback.call(()),
                    "{props.confirmation_button_label}"
                }
            },
            if !props.body.is_empty() {
                p { "{props.body}" }
            }
            {props.children}
        }
    }
}
