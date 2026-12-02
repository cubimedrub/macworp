use std::path::PathBuf;

use dioxus::prelude::*;

use super::fetch::use_inline_url;
use crate::{components::Spinner, storage::IsStorage};

#[derive(Clone, PartialEq, Props)]
pub struct PdfViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The PDF, relative to the project
    pub path: PathBuf,
}

/// Whether the window can show PDF files itself. Provided as a context by the desktop app,
/// which sets it to `false` where its web view has no built-in PDF viewer (Linux: WebKitGTK);
/// without the context (web) a PDF is assumed to be displayable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfSupport(pub bool);

/// PDF in the browser's own viewer: an `<object>` on the window's own protocol (desktop) or the
/// inline download URL with a one-time token (web, like the image viewer), so the browser loads
/// and renders the document itself (page navigation, zoom, search, printing). The object is not
/// sandboxed, which would disable the built-in viewer; the document cannot run script in the
/// origin of the backend. Where the window has no PDF viewer ([`PdfSupport`] is `false`) a message
/// says so and points to the native PDF reader instead of showing an empty frame; a browser
/// that cannot show the file shows the fallback text of the object.
#[component]
pub fn PdfViewer<S: IsStorage + 'static>(props: PdfViewerProps) -> Element {
    let url = use_inline_url::<S>(props.project_id, props.path.clone());
    let name = props.path.to_string_lossy().into_owned();
    if !try_use_context::<PdfSupport>().is_none_or(|support| support.0) {
        return rsx! {
            div {
                class: "alert alert-secondary mb-0",
                role: "status",
                "This window cannot display PDF files: the web view of the Linux app has no built-in PDF viewer. Open {name} with your PDF reader instead: use \"Open folder\" above to reach the file in your file manager."
            }
        };
    }
    let loaded = url.read();
    match &*loaded {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the PDF: {error}" }
        },
        Some(Ok(url)) => rsx! {
            object {
                class: "w-100 border rounded",
                style: "height: 36rem;",
                aria_label: "{name}",
                r#type: "application/pdf",
                data: "{url}",
                div {
                    class: "p-3 text-muted",
                    "This browser cannot display PDF files, use Download to read {name}."
                }
            }
        },
    }
}
