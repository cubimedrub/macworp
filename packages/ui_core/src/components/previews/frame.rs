use std::path::PathBuf;

use dioxus::prelude::*;

use super::fetch::use_inline_url;
use crate::{components::Spinner, storage::IsStorage};

#[derive(Clone, PartialEq, Props)]
pub struct SandboxedFrameProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The document, relative to the project
    pub path: PathBuf,
    /// Height of the frame as a CSS length, e.g. `36rem`
    #[props(default = "36rem".to_string())]
    pub height: String,
}

/// A document that may run script, in a sandboxed `<iframe>` on the
/// project file's address: the window's own protocol on the desktop, the inline download URL
/// with a one-time token on the web (see `use_inline_url`). Used for HTML reports and for SVG
/// files that need their scripts, links or tooltips; plain SVG files are shown as images instead.
#[component]
pub fn SandboxedFrame<S: IsStorage + 'static>(props: SandboxedFrameProps) -> Element {
    let url = use_inline_url::<S>(props.project_id, props.path.clone());
    let name = props.path.to_string_lossy().into_owned();
    let loaded = url.read();
    match &*loaded {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load {name}: {error}" }
        },
        Some(Ok(url)) => rsx! {
            iframe {
                class: "w-100 border rounded bg-white",
                style: "height: {props.height};",
                title: "{name}",
                // A literal, so the attribute is part of the element template and set before the frame loads.
                // Script, popups and downloads work, but there is no `allow-same-origin`: the
                // document gets an opaque origin and cannot reach the API or the page with the
                // user's login. The backend sends the same list as a `Content-Security-Policy`
                // header for these types, a second layer.
                "sandbox": "allow-scripts allow-popups allow-downloads",
                src: "{url}",
            }
        },
    }
}
