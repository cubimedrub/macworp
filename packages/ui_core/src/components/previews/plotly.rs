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
    /// Called once the viewer shows its final state: the chart drawn, or a message instead of a
    /// chart (load error, file missing, not a plot)
    #[props(default)]
    pub on_settled: Option<Callback<()>>,
}

/// Plot file drawn with Plotly: the JSON is fetched with the user's JWT, checked and handed to
/// [`PlotlyChart`]. A file that is no plot shows what is wrong with it.
#[component]
pub fn PlotlyViewer<S: IsStorage + 'static>(props: PlotlyViewerProps) -> Element {
    let bytes = use_file_bytes::<S>(props.project_id, props.path.clone());
    // Without a chart there is nothing that reports back, so the viewer settles by itself
    let on_settled = props.on_settled;
    use_effect(move || {
        let without_chart = match &*bytes.read() {
            None => false,
            Some(Err(_)) | Some(Ok(None)) => true,
            Some(Ok(Some(bytes))) => PlotSpec::parse(bytes).is_err(),
        };
        if let (true, Some(on_settled)) = (without_chart, on_settled) {
            on_settled.call(());
        }
    });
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
                PlotlyChart { version: props.version, spec, on_drawn: props.on_settled }
            },
        },
    }
}
