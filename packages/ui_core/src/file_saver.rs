//! Saving a text file chosen by the user, for example an exported workflow.
//!
//! Without a provided [`FileSaver`] the page hands the text to the browser as a download (web).
//! The desktop app provides a [`FileSaver`] context that opens the native "save as" dialog, as
//! the webview of the window has no download bar.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use dioxus::prelude::*;

/// Result of saving: `Ok(true)` saved, `Ok(false)` the user cancelled the dialog, `Err` the reason
/// it failed.
pub type SaveFuture = Pin<Box<dyn Future<Output = Result<bool, String>>>>;

/// Script of the browser download: receives `[file name, text]`, offers the text as a file and
/// answers `true`.
const DOWNLOAD_SCRIPT: &str = r#"
    const [name, text] = await dioxus.recv();
    const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    dioxus.send(true);
"#;

/// Saves a text file where the user wants it. Provide it as context to replace the browser
/// download.
#[derive(Clone)]
pub struct FileSaver {
    /// Asks for a place and writes the file, given the suggested file name and the content
    save: Arc<dyn Fn(String, String) -> SaveFuture + Send + Sync>,
}

impl FileSaver {
    /// Wraps a save function.
    ///
    /// # Arguments
    /// * `save` - Called with the suggested file name and the text to write
    pub fn new(save: impl Fn(String, String) -> SaveFuture + Send + Sync + 'static) -> Self {
        Self {
            save: Arc::new(save),
        }
    }

    /// The saver provided by the platform, `None` where the browser downloads. Call it in a
    /// component.
    pub fn from_context() -> Option<Self> {
        try_use_context::<Self>()
    }

    /// Saves `text` through this saver, or as a browser download for `None`.
    ///
    /// # Arguments
    /// * `saver` - the platform's saver, see [`Self::from_context`]
    /// * `file_name` - suggested name of the file
    /// * `text` - content of the file
    pub async fn save_text(
        saver: Option<Self>,
        file_name: &str,
        text: &str,
    ) -> Result<bool, String> {
        match saver {
            Some(saver) => (saver.save)(file_name.to_string(), text.to_string()).await,
            None => {
                let mut eval = document::eval(DOWNLOAD_SCRIPT);
                eval.send((file_name, text)).map_err(|e| e.to_string())?;
                eval.recv::<bool>().await.map_err(|e| e.to_string())
            }
        }
    }
}
