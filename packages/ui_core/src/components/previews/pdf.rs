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

/// PDF in the browser's own viewer: an `<object>` on the inline download URL with a one-time
/// token (like the image viewer), so the browser loads and renders the document itself (page
/// navigation, zoom, search, printing). The object is not sandboxed, which would disable the
/// built-in viewer; the document cannot run script in the origin of the backend. Windows without
/// a built-in PDF viewer (the desktop app on some Linux systems) show the fallback text of the
/// object, so the download button of the card is the way to read the file there. Whether the
/// desktop window lets an `<object>` on an `http` address load, or hands it to the system
/// browser as it does for frames, is checked by hand (`docs/manual-testing.md`).
#[component]
pub fn PdfViewer<S: IsStorage + 'static>(props: PdfViewerProps) -> Element {
    let url = use_inline_url::<S>(props.project_id, props.path.clone());
    let name = props.path.to_string_lossy().into_owned();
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
                // Fit the page width, the viewer's default is the whole page
                data: "{url}#view=FitH",
                div {
                    class: "p-3 text-muted",
                    "This window cannot display PDF files, use Download to read {name}."
                }
            }
        },
    }
}
