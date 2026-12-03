use std::sync::atomic::{AtomicUsize, Ordering};

use dioxus::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::components::Spinner;

/// Script that loads a Plotly bundle on demand and draws one chart, see its header comment.
const RENDER_SCRIPT: &str = include_str!("../../assets/plotly-render.js");

/// Plotly.js 2.x, `dist/plotly.min.js` of npm `plotly.js-dist-min`, SHA-256 fc84e3cfa55d23d3654c562ea5deb3c274eb6972a6adf66941d1a821e34825e4
const PLOTLY_2: Asset = asset!("/assets/plotly-2.min.js");
/// Plotly.js 3.x, `dist/plotly.min.js` of npm `plotly.js-dist-min`, SHA-256 8ef4c6ab1369f0019611cbcd2d5b8aafef23e5d19ef58c39d4b4249831fe2180
const PLOTLY_3: Asset = asset!("/assets/plotly-3.min.js");
/// Plotly.js 4.x, `dist/plotly.min.js` of npm `plotly.js-dist-min`, SHA-256 367a0bf2901fce0962aa5eb7b2313b80b09e07fb14a2b19703218717bb21db4f
const PLOTLY_4: Asset = asset!("/assets/plotly-4.min.js");

/// Counter for the element ids of charts.
static NEXT_CHART: AtomicUsize = AtomicUsize::new(1);

/// Major version of Plotly.js a plot file is drawn with. The file name says which: `.plotly.json`
/// and `.plotly2.json` use 2 (what plots written before versions existed need), `.plotly3.json`
/// 3 and `.plotly4.json` 4. The bundles are separate assets and only the one a page needs is
/// loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotlyVersion {
    /// Plotly.js 2.x
    V2,
    /// Plotly.js 3.x
    V3,
    /// Plotly.js 4.x
    V4,
}

impl PlotlyVersion {
    /// The version a plot file name asks for, `None` if it is no plot file name. Case-insensitive.
    ///
    /// # Arguments
    /// * `name` - File name, not a path
    pub fn from_file_name(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let stem = name.strip_suffix(".json")?;
        let (_, marker) = stem.rsplit_once('.')?;
        match marker {
            "plotly" | "plotly2" => Some(Self::V2),
            "plotly3" => Some(Self::V3),
            "plotly4" => Some(Self::V4),
            _ => None,
        }
    }

    /// The major version number.
    pub fn major(self) -> u8 {
        match self {
            Self::V2 => 2,
            Self::V3 => 3,
            Self::V4 => 4,
        }
    }

    /// Address of the bundle of this version.
    fn url(self) -> String {
        match self {
            Self::V2 => PLOTLY_2,
            Self::V3 => PLOTLY_3,
            Self::V4 => PLOTLY_4,
        }
        .to_string()
    }
}

/// The content of a plot file: what `Plotly.newPlot` takes. Only `data` and `layout` are used, a
/// `config` in the file is ignored, so a workflow cannot switch on editing or other page
/// behaviour.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlotSpec {
    /// Traces
    pub data: Vec<Value>,
    /// Layout object, `{}` if the file has none
    pub layout: Value,
}

impl PlotSpec {
    /// Reads a plot file (`{"data": [...], "layout": {...}}`). A byte order mark is dropped.
    ///
    /// # Arguments
    /// * `bytes` - Content of the plot file
    pub fn parse(bytes: &[u8]) -> Result<PlotSpec, String> {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let mut value: Value =
            serde_json::from_slice(bytes).map_err(|error| format!("not valid JSON: {error}"))?;
        let Some(object) = value.as_object_mut() else {
            return Err("expected a JSON object with \"data\" and \"layout\"".to_string());
        };
        let data = match object.remove("data") {
            Some(Value::Array(data)) => data,
            Some(_) => return Err("\"data\" must be a list of traces".to_string()),
            None => return Err("missing \"data\" (the list of traces)".to_string()),
        };
        let layout = match object.remove("layout") {
            None | Some(Value::Null) => Value::Object(Default::default()),
            Some(layout @ Value::Object(_)) => layout,
            Some(_) => return Err("\"layout\" must be an object".to_string()),
        };
        Ok(PlotSpec { data, layout })
    }
}

#[derive(Clone, PartialEq, Props)]
pub struct PlotlyChartProps {
    /// Plotly.js version to draw with
    pub version: PlotlyVersion,
    /// What to draw. Read once when the chart is mounted: give the chart a `key` that changes
    /// with the plot to show another one.
    pub spec: PlotSpec,
    /// Called once the chart is drawn or failed to draw, so a parent that kept the room of a
    /// previous chart can let it go
    #[props(default)]
    pub on_drawn: Option<Callback<()>>,
}

/// A Plotly chart. Loads the bundle of the version on first use (from the app's own assets, no
/// CDN), draws into a white box (Plotly plots assume a light background, in both themes) that
/// takes the height of the chart (a chart narrower than the box, from `layout.width`, is centred), redraws
/// when the window or its own box changes width and frees the chart when the component goes away. Several versions can be on
/// one page.
#[component]
pub fn PlotlyChart(props: PlotlyChartProps) -> Element {
    let id = use_hook(|| {
        format!(
            "plotly-chart-{}",
            NEXT_CHART.fetch_add(1, Ordering::Relaxed)
        )
    });
    let mut eval = use_hook(|| document::eval(RENDER_SCRIPT));
    let spec = props.spec.clone();
    let element_id = id.clone();
    let version = props.version;
    let status = use_resource(move || {
        let spec = spec.clone();
        let element_id = element_id.clone();
        async move {
            eval.send(serde_json::json!({
                "major": version.major(),
                "url": version.url(),
                "id": element_id,
                "spec": spec,
            }))
            .map_err(|error| error.to_string())?;
            let answer: Value = eval.recv().await.map_err(|error| error.to_string())?;
            match answer.get("error").and_then(Value::as_str) {
                Some(message) => Err(message.to_string()),
                None => Ok(()),
            }
        }
    });
    let on_drawn = props.on_drawn;
    use_effect(move || {
        if let (true, Some(on_drawn)) = (status.read().is_some(), on_drawn) {
            on_drawn.call(());
        }
    });
    use_drop(move || {
        // Frees the chart in the page; nothing to do if the page is gone already
        let _ = eval.send("purge");
    });

    rsx! {
        match &*status.read() {
            None => rsx! { Spinner {} },
            Some(Err(error)) => rsx! {
                div { class: "alert alert-danger", role: "alert", "Failed to draw the plot: {error}" }
            },
            Some(Ok(())) => rsx! {},
        }
        div { id: "{id}", class: "bg-white rounded", style: "width: 100%; min-width: 0;" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file name picks the version, `.plotly.json` is the oldest supported one.
    #[test]
    fn version_from_file_name() {
        let cases = [
            ("a.plotly.json", Some(PlotlyVersion::V2)),
            ("a.plotly2.json", Some(PlotlyVersion::V2)),
            ("A.PLOTLY3.JSON", Some(PlotlyVersion::V3)),
            ("dir.v1.plotly4.json", Some(PlotlyVersion::V4)),
            ("a.plotly5.json", None),
            ("a.plotly1.json", None),
            ("data.json", None),
            ("plotly.json", None),
            ("a.plotly.txt", None),
        ];
        for (name, expected) in cases {
            assert_eq!(PlotlyVersion::from_file_name(name), expected, "{name}");
        }
    }

    /// A plot with data and layout parses, the BOM and an unknown config are dropped.
    #[test]
    fn parses_a_plot() {
        let spec = PlotSpec::parse(
            b"\xEF\xBB\xBF{\"data\": [{\"x\": [1, 2], \"type\": \"bar\"}], \"layout\": {\"title\": \"t\"}, \"config\": {\"editable\": true}}",
        )
        .unwrap();
        assert_eq!(spec.data.len(), 1);
        assert_eq!(spec.layout["title"], "t");
    }

    /// A missing layout becomes an empty one.
    #[test]
    fn layout_is_optional() {
        let spec = PlotSpec::parse(br#"{"data": []}"#).unwrap();
        assert_eq!(spec.layout, serde_json::json!({}));
        let spec = PlotSpec::parse(br#"{"data": [], "layout": null}"#).unwrap();
        assert_eq!(spec.layout, serde_json::json!({}));
    }

    /// Anything that is not a plot says what is wrong.
    #[test]
    fn rejects_other_content() {
        for (text, needle) in [
            ("nope", "not valid JSON"),
            ("[1]", "JSON object"),
            (r#"{"layout": {}}"#, "missing \"data\""),
            (r#"{"data": 1}"#, "list of traces"),
            (
                r#"{"data": [], "layout": 3}"#,
                "\"layout\" must be an object",
            ),
        ] {
            let error = PlotSpec::parse(text.as_bytes()).unwrap_err();
            assert!(error.contains(needle), "{text}: {error}");
        }
    }
}
