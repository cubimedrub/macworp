use dioxus::{document::Script, prelude::*};

/// Loads the Plotly library, which the result viewers use for interactive charts. Everything
/// else is styled by the bundled stylesheet, no other external resource is loaded.
#[component]
pub fn PlotlyScript() -> Element {
    rsx! {
        Script { src: "https://cdn.plot.ly/plotly-2.14.0.min.js" }
    }
}
