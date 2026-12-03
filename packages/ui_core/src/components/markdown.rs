use dioxus::prelude::*;

/// Properties of `MarkdownHtml`.
#[derive(Props, Clone, PartialEq)]
pub struct MarkdownHtmlProps {
    /// Sanitized HTML as rendered by the backend (`description_html`, preview endpoint)
    pub html: String,
}

/// Shows a Markdown text the backend already rendered to sanitized HTML.
///
/// The backend removes raw HTML, scripts, event handlers, images and unsafe links before the text
/// reaches the client, so it is placed into the page as it is. Never pass text that did not come
/// from the backend's renderer.
#[component]
pub fn MarkdownHtml(props: MarkdownHtmlProps) -> Element {
    rsx! {
        div { class: "markdown-body", dangerous_inner_html: "{props.html}" }
    }
}
