/// Explains what deleting a user account does to what it owns
pub mod account_deletion_rules;
/// The MAcWorP logo
pub mod brand_logo;
/// A folded card with a title, opened by its header button
pub mod collapsible;
pub mod confirmation_dialog;
/// Bootstrap and the RUB design as `<style>` elements
pub mod design_styles;
/// Text shown instead of an empty list
pub mod empty_state;
/// Failure alert, success note, busy spinner and the per-page action state
pub mod feedback;
pub mod file_browser;
/// Icons by meaning, drawn by the Lucide set
pub mod icon;
/// Icon-only button with a required label
pub mod icon_button;
/// AI help: explain a failed run, store the user's own API key
pub mod llm;
/// Backend-rendered, sanitized Markdown (workflow descriptions)
pub mod markdown;
/// The dialog shell: Escape, backdrop click, focus in, trap and return
pub mod modal;
/// Badge for resources without an owner
pub mod ownerless_badge;
/// Plotly charts: on-demand loading of the Plotly.js bundle of a version and drawing
pub mod plotly;
/// Previews of the renderable files of a folder, shown as cards with viewers
pub mod previews;
pub mod projects;
/// Runs of a project: list, progress bar and logs
pub mod runs;
pub mod separator;
/// Share dialog for projects and workflows
pub mod sharing;
/// Admin switch to list everything
pub mod show_all_toggle;
pub mod spiner;
/// Logos of the organisations behind MAcWorP
pub mod sponsor_logos;
/// Components for workflow integration, e.g. the dynamic paramters.
pub mod workflow_integrations;

// Re-export components
pub use account_deletion_rules::AccountDeletionRules;
pub use brand_logo::{BrandLogo, BrandLogoVariant};
pub use confirmation_dialog::ConfirmationDialog;
pub use design_styles::DesignStyles;
pub use empty_state::EmptyState;
pub use feedback::{use_feedback, BusySpinner, ErrorAlert, Feedback, SuccessAlert};
pub use file_browser::FileBrowser;
pub use icon_button::IconButton;
pub use markdown::MarkdownHtml;
pub use modal::{Modal, ModalSize};
pub use ownerless_badge::OwnerlessBadge;
pub use previews::{LocalFileUrls, PdfSupport, Previews};
pub use show_all_toggle::{ShowAll, ShowAllToggle};
pub use spiner::Spinner;
pub use sponsor_logos::SponsorLogos;
