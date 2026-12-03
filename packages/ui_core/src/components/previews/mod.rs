/// Loading of file bytes for viewers
mod fetch;
/// Sandboxed frame for documents that run script
mod frame;
/// Image viewer with a full-size lightbox
mod image;
/// Zoom and position state of the image lightbox
mod image_view;
/// Which viewer a previewable file gets
pub mod kind;
/// Addresses of project files in the desktop window's own protocol
pub mod local_url;
/// Multi viewer: drop-down over the plots of a folder
mod multi;
/// PDF viewer in the browser's own viewer
pub mod pdf;
/// Plotly plot viewer
mod plotly;
/// The Preview section of a project page
mod section;
/// Spreadsheet viewer: sheet selector around the table viewer
mod spreadsheet;
/// SVG viewer, static or interactive
mod svg;
/// Table viewer for CSV and TSV files
mod table;
/// Page and sort state of the table viewer
mod table_view;
/// Text viewer
mod text;

pub use kind::PreviewKind;
pub use local_url::LocalFileUrls;
pub use pdf::PdfSupport;
pub use section::Previews;
