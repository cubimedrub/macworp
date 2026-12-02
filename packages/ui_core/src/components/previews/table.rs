use std::path::PathBuf;

use dioxus::prelude::*;
use macworp_core::responses::TableCell;

use super::table_view::{TableView, PAGE_ROWS};
use crate::{
    client::{Client, TableRequest},
    components::{
        icon::{Icon, IconName},
        Spinner,
    },
    configuration::Configuration,
    storage::IsStorage,
};

/// Text of a cell. Empty cells show nothing.
///
/// # Arguments
/// * `cell` - The cell
pub fn cell_text(cell: &TableCell) -> String {
    match cell {
        TableCell::Empty(()) => String::new(),
        TableCell::Bool(value) => value.to_string(),
        TableCell::Integer(value) => value.to_string(),
        TableCell::Float(value) => value.to_string(),
        TableCell::Text(text) => text.clone(),
    }
}

#[derive(Clone, PartialEq, Props)]
pub struct TableViewerProps {
    /// The project the file belongs to
    pub project_id: i64,
    /// The table file, relative to the project
    pub path: PathBuf,
    /// Sheet of a spreadsheet, the first one if `None`. The value is read once per mount: the
    /// caller gives the viewer a `key` per sheet so a new sheet starts with a fresh page and sort.
    #[props(default)]
    pub sheet: Option<String>,
}

/// Table of a CSV/TSV file or of one sheet of a spreadsheet: the backend sends one page of 50 rows at a time, a click on a column
/// header sorts the whole table by it, and previous/next buttons move between pages. Cells are
/// shown as text, never as markup; numbers are right-aligned.
#[component]
pub fn TableViewer<S: IsStorage + 'static>(props: TableViewerProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let mut view = use_signal(TableView::default);
    let project_id = props.project_id;
    let path = props.path.clone();
    let sheet = props.sheet.clone();
    let page = use_resource(move || {
        let path = path.clone();
        let sheet = sheet.clone();
        let current = view();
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
                .table(
                    &jwt,
                    project_id,
                    &path,
                    TableRequest {
                        sheet,
                        offset: current.offset(),
                        limit: PAGE_ROWS,
                        sort: current.sort,
                        descending: current.descending,
                    },
                )
                .await
                .map_err(|error| error.to_string())
        }
    });

    let loaded = page.read();
    let Some(result) = &*loaded else {
        return rsx! { Spinner {} };
    };
    let table = match result {
        Err(error) => {
            return rsx! {
                div { class: "alert alert-danger mb-0", role: "alert", "Failed to load the table: {error}" }
            };
        }
        Ok(None) => return rsx! { div { class: "text-muted", "File not ready yet." } },
        Ok(Some(table)) => table,
    };
    if table.columns.is_empty() {
        return rsx! { div { class: "text-muted", "The file is empty." } };
    }
    let current = view();
    let total = table.total_rows;
    rsx! {
        div {
            class: "table-responsive border rounded",
            style: "max-height: 24rem; overflow: auto;",
            table {
                class: "table table-sm table-striped mb-0",
                thead {
                    tr {
                        for (index, name) in table.columns.iter().enumerate() {
                            th {
                                key: "{index}",
                                class: "text-nowrap",
                                style: "position: sticky; top: 0; z-index: 1; cursor: pointer; \
                                    background-color: var(--bs-body-bg); \
                                    box-shadow: inset 0 -1px 0 var(--bs-border-color);",
                                "aria-sort": if current.sort == Some(index) {
                                    if current.descending { "descending" } else { "ascending" }
                                } else { "none" },
                                onclick: move |_| view.write().click_column(index),
                                "{name}"
                                if current.sort == Some(index) {
                                    if current.descending {
                                        Icon { name: IconName::ArrowDown }
                                    } else {
                                        Icon { name: IconName::ArrowUp }
                                    }
                                }
                            }
                        }
                    }
                }
                tbody {
                    for (row_index, row) in table.rows.iter().enumerate() {
                        tr {
                            key: "{row_index}",
                            for (index, cell) in row.iter().enumerate() {
                                td {
                                    key: "{index}",
                                    class: if matches!(cell, TableCell::Integer(_) | TableCell::Float(_)) { "text-end" } else { "" },
                                    "{cell_text(cell)}"
                                }
                            }
                        }
                    }
                }
            }
        }
        div {
            class: "d-flex align-items-center gap-2 mt-2",
            button {
                class: "btn btn-sm btn-outline-primary",
                r#type: "button",
                disabled: !current.has_previous(),
                onclick: move |_| view.write().page -= 1,
                "Previous"
            }
            span { class: "small", "{current.range_label(total)}" }
            button {
                class: "btn btn-sm btn-outline-primary",
                r#type: "button",
                disabled: !current.has_next(total),
                onclick: move |_| view.write().page += 1,
                "Next"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells print as their value, empty ones as nothing.
    #[test]
    fn cells_print_as_text() {
        assert_eq!(cell_text(&TableCell::Empty(())), "");
        assert_eq!(cell_text(&TableCell::Integer(3)), "3");
        assert_eq!(cell_text(&TableCell::Float(1.5)), "1.5");
        assert_eq!(cell_text(&TableCell::Bool(true)), "true");
        assert_eq!(cell_text(&TableCell::Text("a".into())), "a");
    }
}
