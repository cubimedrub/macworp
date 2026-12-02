use dioxus::prelude::*;

use crate::{router::IsRouter, storage::IsStorage, theme::ThemeToggle};

/// Layout of pages without navigation (login, errors): content centred in a viewport-high pane,
/// with the theme switch in the corner.
#[component]
pub fn OnePane<R: IsRouter, S: IsStorage + 'static>() -> Element {
    rsx!(
        div {
            class: "position-relative",
            div {
                class: "position-absolute top-0 end-0 m-3",
                style: "z-index: 1;",
                ThemeToggle::<S> {}
            }
            main {
                class: "shell-center",
                div {
                    class: "w-100 shell-center-content",
                    Outlet::<R> {}
                }
            }
        }
    )
}
