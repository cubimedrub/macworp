/// Loading of file bytes for viewers
mod fetch;
/// Which viewer a previewable file gets
pub mod kind;
/// The Preview section of a project page
mod section;
/// Text viewer
mod text;

pub use kind::PreviewKind;
pub use section::Previews;
