use dioxus::prelude::*;
use macworp_ui_core::components::file_browser::{
    CreateFolderProps, DeletePathProps, DownloadPathProps, IsFileBrowser,
};
use macworp_ui_core::components::icon::{Icon, IconName};
use std::path::PathBuf;
use thiserror::Error;

use crate::storage::Storage;

#[derive(Debug, Error)]
pub enum Error {
    /// The system could not open the file with its default application
    #[error("Failed to open the file: {0}")]
    Open(#[from] opener::OpenError),
    /// The task that opens the file failed
    #[error("Failed to open the file: {0}")]
    Task(#[from] tokio::task::JoinError),
}

/// Immutable file browser for desktop use where the user is supposed
/// to use the native file explorer
pub struct FileBrowser;

impl IsFileBrowser for FileBrowser {
    type Storage = Storage;
    type Error = Error;

    const CreateFolder: Component<CreateFolderProps> = |_props| {
        rsx! {}
    };

    const PathDelete: Component<DeletePathProps> = |_props| {
        rsx! {}
    };

    /// Opens a file with the default application of the system (a browser for an HTML report, the
    /// PDF reader for a PDF). The folder of the project on this machine is known to the
    /// desktop, so the file itself is opened and no copy is made.
    const PathOpen: Component<DownloadPathProps> = |props| {
        let mut open_action = use_action(move |file: PathBuf| async move {
            tokio::task::spawn_blocking(move || opener::open(file)).await??;
            Ok::<(), Error>(())
        });
        let Some(root) = props.project.read().local_path.clone() else {
            return rsx! {};
        };
        let failure = open_action
            .value()
            .and_then(|result| result.err().map(|error| error.to_string()));
        rsx! {
            button {
                class: if failure.is_some() { "btn btn-sm btn-outline-danger" } else { "btn btn-sm btn-outline-secondary" },
                r#type: "button",
                title: failure.unwrap_or_else(|| "Open with the default application".to_string()),
                aria_label: "Open with the default application",
                onclick: move |_| open_action.call(root.join(&props.path)),
                Icon { name: IconName::OpenExternal }
            }
        }
    };

    /// The desktop app works on the files directly, so it offers no download.
    const PathDownload: Component<DownloadPathProps> = |_props| {
        rsx! {}
    };
}
