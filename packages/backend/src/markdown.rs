//! Markdown to sanitized HTML, used for workflow descriptions.
//!
//! The UI puts the result into the page as HTML, so everything the author wrote that is not plain
//! Markdown (raw HTML, scripts, event handlers, `javascript:` links, styles) is removed
//! here, on the server, before it reaches any client. Images are kept only with an `https` source.

use std::collections::HashSet;

use pulldown_cmark::{Event, Options, Parser, html};

/// Longest description accepted, in bytes.
pub const MAX_DESCRIPTION_BYTES: usize = 20 * 1024;

/// Renders a Markdown text as HTML that is safe to embed in a page.
///
/// # Arguments
/// * `source` - the Markdown text; raw HTML inside it is dropped, not passed through
///
/// Returns the sanitized HTML, an empty string for blank input. Links open in a new tab with
/// `rel="noopener noreferrer"`; only `http`, `https` and `mailto` targets survive. An image keeps
/// its `src` only if that is an `https` URL, otherwise the `<img>` is left without a source.
pub fn render_markdown(source: &str) -> String {
    if source.trim().is_empty() {
        return String::new();
    }
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    // Raw HTML events are turned into nothing before rendering, ammonia is the second layer.
    let parser = Parser::new_ext(source, options)
        .filter(|event| !matches!(event, Event::Html(_) | Event::InlineHtml(_)));
    let mut rendered = String::new();
    html::push_html(&mut rendered, parser);

    ammonia::Builder::default()
        .url_relative(ammonia::UrlRelative::Deny)
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            // Only https images: no plain http, no data: URI, no relative path.
            ("img", "src") if !value.to_ascii_lowercase().starts_with("https://") => None,
            _ => Some(value.into()),
        })
        .link_rel(Some("noopener noreferrer"))
        .set_tag_attribute_value("a", "target", "_blank")
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .clean(&rendered)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_input_gives_nothing() {
        assert_eq!(render_markdown(""), "");
        assert_eq!(render_markdown("  \n "), "");
    }

    #[test]
    fn common_markdown_is_kept() {
        let html = render_markdown(
            "# Title\n\n* one\n* two\n\n`code` and **bold**\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        );
        for expected in [
            "<h1>Title</h1>",
            "<li>one</li>",
            "<code>code</code>",
            "<strong>bold</strong>",
            "<table>",
            "<td>2</td>",
        ] {
            assert!(html.contains(expected), "{expected} missing in {html}");
        }
    }

    #[test]
    fn scripts_and_raw_html_are_removed() {
        let html = render_markdown(
            "hi <script>alert(1)</script> <b onclick=\"x()\">b</b>\n\n<div style=\"x\">d</div>",
        );
        assert!(!html.contains("script"), "{html}");
        assert!(!html.contains("onclick"), "{html}");
        assert!(!html.contains("style"), "{html}");
        assert!(!html.contains("<div"), "{html}");
    }

    #[test]
    fn dangerous_links_and_handlers_are_removed() {
        let html = render_markdown(
            "[x](javascript:alert(1)) <img src=\"https://a/b.png\" onerror=alert(1)>",
        );
        assert!(!html.contains("javascript"), "{html}");
        assert!(!html.contains("onerror"), "{html}");
    }

    #[test]
    fn only_https_images_keep_their_source() {
        let kept = render_markdown("![logo](https://example.org/a.png)");
        assert!(
            kept.contains(r#"src="https://example.org/a.png""#),
            "{kept}"
        );
        assert!(kept.contains(r#"alt="logo""#), "{kept}");
        for blocked in [
            "![i](http://example.org/a.png)",
            "![i](data:image/png;base64,AAAA)",
            "![i](docs/a.png)",
            "![i](//example.org/a.png)",
            "![i](javascript:alert(1))",
        ] {
            let html = render_markdown(blocked);
            assert!(!html.contains("src="), "{blocked}: {html}");
        }
    }

    #[test]
    fn links_open_safely_in_a_new_tab() {
        let html = render_markdown("[site](https://example.org) [mail](mailto:a@b.de)");
        assert!(html.contains(r#"href="https://example.org""#), "{html}");
        assert!(html.contains(r#"target="_blank""#), "{html}");
        assert!(html.contains(r#"rel="noopener noreferrer""#), "{html}");
        assert!(html.contains("mailto:a@b.de"), "{html}");
    }
}
