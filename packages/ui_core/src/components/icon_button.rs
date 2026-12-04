use dioxus::prelude::*;

use crate::components::icon::{Icon, IconName};

/// Props of [`IconButton`]
#[derive(Clone, PartialEq, Props)]
pub struct IconButtonProps {
    /// The icon drawn in the button
    pub icon: IconName,
    /// What the button does in words; it becomes the tooltip and the accessible name, since an
    /// icon alone tells a screen reader nothing
    pub label: String,
    /// Bootstrap classes of the button
    #[props(default = "btn btn-outline-secondary btn-sm".to_string())]
    pub class: String,
    /// Whether the button is disabled
    #[props(default)]
    pub disabled: bool,
    /// Called when the button is clicked
    pub onclick: EventHandler<MouseEvent>,
}

/// A button that shows only an icon. The `label` is required and used as tooltip and accessible
/// name, so no icon-only button is unnamed. The button is `type=button` and does not submit a form.
///
/// # Arguments
/// * `icon` - the icon
/// * `label` - what the button does, as tooltip and accessible name
/// * `class` - Bootstrap classes, a small secondary outline button by default
/// * `disabled` - whether it can be clicked
/// * `onclick` - the click handler
#[component]
pub fn IconButton(props: IconButtonProps) -> Element {
    rsx! {
        button {
            class: props.class,
            r#type: "button",
            title: "{props.label}",
            aria_label: "{props.label}",
            disabled: props.disabled,
            onclick: move |event| props.onclick.call(event),
            Icon { name: props.icon }
        }
    }
}
