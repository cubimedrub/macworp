use std::path::PathBuf;

use dioxus::prelude::*;

use super::fetch::use_file_bytes;
use crate::{components::Spinner, storage::IsStorage};

/// Text of a file for display. Bytes that are not valid UTF-8 are replaced by U+FFFD, so a file
/// in another encoding still shows, and a leading byte order mark is dropped.
///
/// # Arguments
/// * `bytes` - Content of the file
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

#[derive(Clone, PartialEq, Props)]
pub struct TextViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The text file, relative to the project
    pub path: PathBuf,
}

/// Plain text file in a monospace block that scrolls inside the card (long lines scroll sideways
/// instead of wrapping, so columns stay aligned). The text is shown as text, never as markup.
#[component]
pub fn TextViewer<S: IsStorage + 'static>(props: TextViewerProps) -> Element {
    let bytes = use_file_bytes::<S>(props.project_id, props.path.clone());
    let loaded = bytes.read();
    match &*loaded {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the text: {error}" }
        },
        Some(Ok(None)) => rsx! {
            div { class: "text-muted", "File not ready yet." }
        },
        Some(Ok(Some(bytes))) if bytes.is_empty() => rsx! {
            div { class: "text-muted", "The file is empty." }
        },
        Some(Ok(Some(bytes))) => {
            let text = decode_text(bytes);
            rsx! {
                pre {
                    class: "border rounded p-2 mb-0",
                    style: "max-height: 24rem; overflow: auto;",
                    "{text}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valid UTF-8 is shown as it is, including line breaks.
    #[test]
    fn utf8_is_kept() {
        assert_eq!(decode_text("Grüße\r\nzwei".as_bytes()), "Grüße\r\nzwei");
    }

    /// A byte order mark is dropped, other bytes are not touched.
    #[test]
    fn byte_order_mark_is_dropped() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFabc"), "abc");
    }

    /// Invalid UTF-8 (e.g. Latin-1) is replaced instead of failing.
    #[test]
    fn invalid_bytes_are_replaced() {
        assert_eq!(decode_text(b"caf\xE9"), "caf\u{FFFD}");
    }
}
