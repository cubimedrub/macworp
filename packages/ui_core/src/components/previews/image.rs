use std::path::PathBuf;

use dioxus::prelude::*;

use super::{fetch::use_inline_url, image_view::ImageView};
use crate::{
    components::{
        icon::{Icon, IconName},
        Spinner,
    },
    storage::IsStorage,
};

#[derive(Clone, PartialEq, Props)]
pub struct ImageViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The image, relative to the project
    pub path: PathBuf,
}

/// Image that fits the card; a click opens it full size in [`ImageLightbox`] to zoom, rotate and
/// move it. The `<img>` loads the file itself (the window's own protocol on the desktop, else the
/// inline URL of the backend with a one-time token), so the browser streams, decodes and caches it and no image data passes through the
/// UI. An SVG shown this way cannot run script.
#[component]
pub fn ImageViewer<S: IsStorage + 'static>(props: ImageViewerProps) -> Element {
    let url = use_inline_url::<S>(props.project_id, props.path.clone());
    let mut open = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let name = props.path.to_string_lossy().into_owned();
    let loaded = url.read();
    match &*loaded {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the image: {error}" }
        },
        Some(Ok(_)) if failed() => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "The browser could not display {name}." }
        },
        Some(Ok(url)) => rsx! {
            div {
                class: "text-center",
                style: "cursor: zoom-in;",
                title: "Click to enlarge",
                onclick: move |_| open.set(true),
                img {
                    class: "img-fluid rounded",
                    style: "max-height: 24rem;",
                    src: "{url}",
                    alt: "{name}",
                    draggable: "false",
                    onerror: move |_| failed.set(true),
                }
            }
            if open() {
                ImageLightbox::<S> {
                    project_id: props.project_id,
                    path: props.path.clone(),
                    on_close: move |_| open.set(false),
                }
            }
        },
    }
}

#[derive(Clone, PartialEq, Props)]
struct ImageLightboxProps {
    /// The project the file belongs to
    project_id: i64,
    /// The image, relative to the project
    path: PathBuf,
    /// Called when the user closes the viewer
    on_close: Callback<()>,
}

/// Full-window image viewer: zoom with the buttons, the keys `+`/`-` or the mouse wheel, move by
/// dragging, rotate with the button or `R`, back to fit with `0`, close with `Esc` or the close
/// button. Covers the whole window, so it keeps the dark backdrop of the modals. Away from the desktop it
/// asks for its own one-time token, the one of the thumbnail is used up.
#[component]
fn ImageLightbox<S: IsStorage + 'static>(props: ImageLightboxProps) -> Element {
    let url = use_inline_url::<S>(props.project_id, props.path.clone());
    let mut view = use_signal(ImageView::default);
    // Where the pointer was at the last move while the button is held
    let mut drag: Signal<Option<(f64, f64)>> = use_signal(|| None);
    let on_close = props.on_close;
    let name = props.path.to_string_lossy().into_owned();

    rsx! {
        div {
            class: "modal show d-block",
            tabindex: "0",
            role: "dialog",
            aria_modal: "true",
            aria_label: "{name}",
            // Takes the keyboard focus so the keys work at once
            onmounted: move |event| async move {
                let _ = event.data().set_focus(true).await;
            },
            onkeydown: move |event| match event.key() {
                Key::Escape => on_close.call(()),
                Key::Character(character) => match character.as_str() {
                    "+" | "=" => view.set(view().zoomed(ImageView::BUTTON_STEP)),
                    "-" => view.set(view().zoomed(1.0 / ImageView::BUTTON_STEP)),
                    "0" => view.set(ImageView::default()),
                    "r" | "R" => view.set(view().rotated()),
                    _ => {}
                },
                _ => {}
            },
            div {
                class: "modal-dialog modal-fullscreen m-0",
                div {
                    class: "modal-content",
                    div {
                        class: "modal-header py-2",
                        h5 { class: "modal-title me-auto text-truncate", "{name}" }
                        div {
                            class: "btn-group me-3",
                            role: "group",
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                aria_label: "Zoom out",
                                title: "Zoom out (-)",
                                onclick: move |_| view.set(view().zoomed(1.0 / ImageView::BUTTON_STEP)),
                                Icon { name: IconName::ZoomOut }
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                title: "Fit to window (0)",
                                onclick: move |_| view.set(ImageView::default()),
                                "{view().percent()} %"
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                aria_label: "Zoom in",
                                title: "Zoom in (+)",
                                onclick: move |_| view.set(view().zoomed(ImageView::BUTTON_STEP)),
                                Icon { name: IconName::ZoomIn }
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                aria_label: "Rotate",
                                title: "Rotate (R)",
                                onclick: move |_| view.set(view().rotated()),
                                Icon { name: IconName::RotateRight }
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                aria_label: "Fit to window",
                                title: "Fit to window (0)",
                                onclick: move |_| view.set(ImageView::default()),
                                Icon { name: IconName::Maximize }
                            }
                        }
                        button {
                            class: "btn-close",
                            r#type: "button",
                            aria_label: "Close",
                            onclick: move |_| on_close.call(()),
                        }
                    }
                    div {
                        class: "modal-body d-flex align-items-center justify-content-center overflow-hidden p-0",
                        style: "touch-action: none; user-select: none; cursor: grab;",
                        onwheel: move |event| {
                            let up = event.delta().strip_units().y < 0.0;
                            let step = if up { ImageView::WHEEL_STEP } else { 1.0 / ImageView::WHEEL_STEP };
                            view.set(view().zoomed(step));
                        },
                        onmousedown: move |event| {
                            let point = event.client_coordinates();
                            drag.set(Some((point.x, point.y)));
                        },
                        onmousemove: move |event| {
                            if let Some((x, y)) = drag() {
                                let point = event.client_coordinates();
                                view.set(view().panned(point.x - x, point.y - y));
                                drag.set(Some((point.x, point.y)));
                            }
                        },
                        onmouseup: move |_| drag.set(None),
                        onmouseleave: move |_| drag.set(None),
                        match &*url.read() {
                            None => rsx! { Spinner {} },
                            Some(Err(error)) => rsx! {
                                div { class: "alert alert-danger", role: "alert", "Failed to load the image: {error}" }
                            },
                            Some(Ok(url)) => rsx! {
                                img {
                                    style: "max-width: 100%; max-height: 100%; transform: {view().transform()};",
                                    src: "{url}",
                                    alt: "{name}",
                                    draggable: "false",
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}
