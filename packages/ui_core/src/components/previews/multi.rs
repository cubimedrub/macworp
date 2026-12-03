use std::{path::PathBuf, rc::Rc};

use dioxus::prelude::*;

use super::plotly::PlotlyViewer;
use crate::{
    client::Client,
    components::{plotly::PlotlyVersion, Spinner},
    configuration::Configuration,
    storage::IsStorage,
};

/// The plot files among the names of a folder, sorted by name, each with the Plotly version its
/// name asks for. Everything else (other JSON files, sidecars, unknown versions) is left out.
///
/// # Arguments
/// * `names` - File names of the folder, not paths
pub fn plot_entries(names: &[String]) -> Vec<(String, PlotlyVersion)> {
    let mut entries: Vec<(String, PlotlyVersion)> = names
        .iter()
        .filter(|name| !macworp_core::paths::is_editor_leftover_name(name))
        .filter_map(|name| Some((name.clone(), PlotlyVersion::from_file_name(name)?)))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

#[derive(Clone, PartialEq, Props)]
pub struct MultiPlotViewerProps {
    /// The project the folder belongs to
    pub project_id: i64,
    /// The folder of plot files, relative to the project
    pub path: PathBuf,
}

/// Folder of plots: a drop-down with the plot files of the folder above the Plotly viewer of the
/// selected one. The first plot is selected at the start; choosing another remounts the viewer,
/// which loads the file and draws a fresh chart; the area keeps the height of the previous plot
/// until the new one is drawn, so the page does not jump. The folder is listed once per mount.
#[component]
pub fn MultiPlotViewer<S: IsStorage + 'static>(props: MultiPlotViewerProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let configuration = use_context::<Signal<Configuration>>();
    let project_id = props.project_id;
    let path = props.path.clone();
    let listing = use_resource(move || {
        let path = path.clone();
        async move {
            let jwt = storage
                .read()
                .jwt()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Not logged in".to_string())?;
            let configuration = configuration.read().clone();
            let client = Client::new(
                configuration.base_url().to_string(),
                configuration.timeout(),
            );
            client
                .projects()
                .project(&jwt, project_id, path)
                .await
                .map_err(|error| error.to_string())
        }
    });
    let mut selected = use_signal(|| 0usize);
    // The plot area, to measure it before another plot replaces it
    let mut area = use_signal(|| None::<Rc<MountedData>>);
    // Height (px) of the previous plot, kept until the new one is drawn so the page does not
    // shrink and scroll up while the new plot loads
    let mut held_height = use_signal(|| None::<f64>);
    let choose = move |position: usize| {
        let mounted = area.peek().clone();
        spawn(async move {
            if let Some(mounted) = mounted {
                if let Ok(rect) = mounted.get_client_rect().await {
                    held_height.set(Some(rect.size.height));
                }
            }
            selected.set(position);
        });
    };

    let loaded = listing.read();
    let entries = match &*loaded {
        None => return rsx! { Spinner {} },
        Some(Err(error)) => {
            return rsx! {
                div { class: "alert alert-danger mb-0", role: "alert", "Failed to list the plots: {error}" }
            };
        }
        Some(Ok(project)) => plot_entries(&project.files),
    };
    if entries.is_empty() {
        return rsx! { div { class: "text-muted", "No plot files in this folder yet." } };
    }
    let index = selected().min(entries.len() - 1);
    let (name, version) = entries[index].clone();
    rsx! {
        select {
            class: "form-select form-select-sm mb-2",
            "aria-label": "Plot",
            onchange: move |event| {
                if let Ok(position) = event.value().parse::<usize>() {
                    choose(position);
                }
            },
            for (position, (entry, _)) in entries.iter().enumerate() {
                option {
                    key: "{position}",
                    value: "{position}",
                    selected: position == index,
                    "{entry}"
                }
            }
        }
        div {
            style: if let Some(height) = held_height() { "min-height: {height}px" } else { "" },
            onmounted: move |event| area.set(Some(event.data())),
            // One-element loop: the key (the plot index) remounts the viewer with the chosen file
            for name in [name] {
                PlotlyViewer::<S> {
                    key: "{index}",
                    project_id,
                    path: props.path.join(&name),
                    version,
                    on_settled: move |_| held_height.set(None),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    /// Only plot files are kept, sorted, with the version of their name.
    #[test]
    fn keeps_sorted_plot_files_with_versions() {
        let entries = plot_entries(&names(&[
            "b.plotly3.json",
            "a.plotly.json",
            "data.json",
            "c.plotly5.json",
            "a.plotly.json.mmdata",
            "~$d.plotly.json",
            "e.PLOTLY4.JSON",
        ]));
        assert_eq!(
            entries,
            vec![
                ("a.plotly.json".to_string(), PlotlyVersion::V2),
                ("b.plotly3.json".to_string(), PlotlyVersion::V3),
                ("e.PLOTLY4.JSON".to_string(), PlotlyVersion::V4),
            ]
        );
    }

    /// A folder without plot files gives no entries.
    #[test]
    fn no_plots_no_entries() {
        assert!(plot_entries(&[]).is_empty());
        assert!(plot_entries(&names(&["notes.txt", "x.json"])).is_empty());
    }
}
