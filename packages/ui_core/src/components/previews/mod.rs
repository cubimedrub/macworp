/// Loading of file bytes for viewers
mod fetch;
/// Image viewer with a full-size lightbox
mod image;
/// Zoom and position state of the image lightbox
mod image_view;
/// Which viewer a previewable file gets
pub mod kind;
/// PDF viewer in the browser's own viewer
mod pdf;
/// The Preview section of a project page
mod section;
/// Text viewer
mod text;

pub use kind::PreviewKind;
pub use section::Previews;
