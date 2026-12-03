use std::path::PathBuf;

use dioxus::prelude::*;

use super::fetch::use_file_bytes;
use crate::{
    components::{
        plotly::{PlotSpec, PlotlyChart, PlotlyVersion},
        Spinner,
    },
    storage::IsStorage,
};

#[derive(Clone, PartialEq, Props)]
pub struct PlotlyViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The plot file (`.plotly.json`, `.plotly3.json`, ...), relative to the project
    pub path: PathBuf,
    /// Plotly.js version the file name asks for
    pub version: PlotlyVersion,
}

/// Plot file drawn with Plotly: the JSON is fetched with the user's JWT, checked and handed to
/// [`PlotlyChart`]. A file that is no plot shows what is wrong with it.
#[component]
pub fn PlotlyViewer<S: IsStorage + 'static>(props: PlotlyViewerProps) -> Element {
    let bytes = use_file_bytes::<S>(props.project_id, props.path.clone());
    let loaded = bytes.read();
    match &*loaded {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the plot: {error}" }
        },
        Some(Ok(None)) => rsx! {
            div { class: "text-muted", "File not ready yet." }
        },
        Some(Ok(Some(bytes))) => match PlotSpec::parse(bytes) {
            Err(error) => rsx! {
                div { class: "alert alert-danger mb-0", role: "alert", "Not a Plotly file: {error}" }
            },
            Ok(spec) => rsx! {
                PlotlyChart { version: props.version, spec }
            },
        },
    }
}
