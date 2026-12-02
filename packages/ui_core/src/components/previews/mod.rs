/// Which viewer a previewable file gets
pub mod kind;
/// The Preview section of a project page
mod section;

pub use kind::PreviewKind;
pub use section::Previews;
