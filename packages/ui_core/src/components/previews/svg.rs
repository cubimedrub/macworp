use std::path::PathBuf;

use dioxus::prelude::*;

use super::{frame::SandboxedFrame, image::ImageViewer};
use crate::storage::IsStorage;

/// Whether an SVG file is shown interactive (in a frame that runs its script) from the start:
/// files named `*.interactive.svg` are, as their authors say they need it. Case-insensitive.
///
/// # Arguments
/// * `name` - File name or path
pub fn starts_interactive(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".interactive.svg")
}

#[derive(Clone, PartialEq, Props)]
pub struct SvgViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The SVG file, relative to the project
    pub path: PathBuf,
    /// Whether the file runs its script in a frame (interactive) or is shown as a picture
    pub interactive: bool,
}

/// SVG in one of two modes, never embedded into the page itself (its script, styles and ids
/// would reach the application):
/// * **static**: as an image, like a PNG, with the zoom viewer; script in it does not run
/// * **interactive**: in a sandboxed frame ([`SandboxedFrame`]) where its script, links and
///   tooltips work, without access to the application
///
/// The mode is chosen with the switch in the header of the preview card; `*.interactive.svg`
/// files start interactive (see [`starts_interactive`]).
#[component]
pub fn SvgViewer<S: IsStorage + 'static>(props: SvgViewerProps) -> Element {
    if props.interactive {
        rsx! {
            SandboxedFrame::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
                height: "28rem",
            }
        }
    } else {
        rsx! {
            ImageViewer::<S> { project_id: props.project_id, path: props.path.clone() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only `.interactive.svg` files start interactive, whatever the case.
    #[test]
    fn interactive_files_are_recognised() {
        assert!(starts_interactive("plot.interactive.svg"));
        assert!(starts_interactive("out/Plot.INTERACTIVE.SVG"));
        assert!(!starts_interactive("plot.svg"));
        assert!(!starts_interactive("interactive.svg"));
        assert!(!starts_interactive("plot.interactive.png"));
    }
}
