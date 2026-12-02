use std::path::PathBuf;

use dioxus::prelude::*;

use super::table::TableViewer;
use crate::{
    client::Client, components::Spinner, configuration::Configuration, storage::IsStorage,
};

/// Up to this many sheets are shown as tabs, more in a drop-down list.
const MAX_TABS: usize = 6;

/// Whether the sheets fit as tabs.
///
/// # Arguments
/// * `count` - Number of sheets
pub fn fits_tabs(count: usize) -> bool {
    count <= MAX_TABS
}

#[derive(Clone, PartialEq, Props)]
pub struct SpreadsheetViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The spreadsheet (`.xlsx`, `.ods`), relative to the project
    pub path: PathBuf,
}

/// Spreadsheet: a sheet selector (tabs, or a drop-down for many sheets) above the table viewer of
/// the selected sheet. The first sheet is selected at the start; choosing another sheet starts
/// the table with a fresh page and sort.
#[component]
pub fn SpreadsheetViewer<S: IsStorage + 'static>(props: SpreadsheetViewerProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let project_id = props.project_id;
    let path = props.path.clone();
    let sheets = use_resource(move || {
        let path = path.clone();
        async move {
            let jwt = storage
                .read()
                .jwt()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Not logged in".to_string())?;
            let config = config.read().clone();
            let client = Client::new(config.base_url().to_string(), config.timeout());
            client
                .projects()
                .table_sheets(&jwt, project_id, &path)
                .await
                .map_err(|error| error.to_string())
        }
    });
    let mut selected = use_signal(|| 0usize);

    let loaded = sheets.read();
    let names = match &*loaded {
        None => return rsx! { Spinner {} },
        Some(Err(error)) => {
            return rsx! {
                div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the spreadsheet: {error}" }
            };
        }
        Some(Ok(None)) => return rsx! { div { class: "text-muted", "File not ready yet." } },
        Some(Ok(Some(sheets))) => &sheets.sheets,
    };
    if names.is_empty() {
        return rsx! { div { class: "text-muted", "The spreadsheet has no sheets." } };
    }
    let index = selected().min(names.len() - 1);
    let name = names[index].clone();
    rsx! {
        if fits_tabs(names.len()) {
            ul {
                class: "nav nav-tabs mb-2",
                role: "tablist",
                for (position, sheet) in names.iter().enumerate() {
                    li {
                        key: "{position}",
                        class: "nav-item",
                        role: "presentation",
                        button {
                            class: if position == index { "nav-link active" } else { "nav-link" },
                            r#type: "button",
                            role: "tab",
                            "aria-selected": position == index,
                            onclick: move |_| selected.set(position),
                            "{sheet}"
                        }
                    }
                }
            }
        } else {
            select {
                class: "form-select form-select-sm mb-2",
                "aria-label": "Sheet",
                onchange: move |event| {
                    if let Ok(position) = event.value().parse::<usize>() {
                        selected.set(position);
                    }
                },
                for (position, sheet) in names.iter().enumerate() {
                    option {
                        key: "{position}",
                        value: "{position}",
                        selected: position == index,
                        "{sheet}"
                    }
                }
            }
        }
        // One-element loop: the key (the sheet index) remounts the viewer with fresh page and sort
        for sheet in [name] {
            TableViewer::<S> {
                key: "{index}",
                project_id: props.project_id,
                path: props.path.clone(),
                sheet: Some(sheet),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few sheets get tabs, many get a list.
    #[test]
    fn tabs_up_to_the_limit() {
        assert!(fits_tabs(1));
        assert!(fits_tabs(MAX_TABS));
        assert!(!fits_tabs(MAX_TABS + 1));
    }
}
