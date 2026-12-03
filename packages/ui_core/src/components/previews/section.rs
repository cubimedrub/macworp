use std::path::PathBuf;

use dioxus::prelude::*;
use macworp_core::responses::{
    DirectoryViewerResponse, ProjectFileMetadataResponse, ProjectResponse,
};

use super::{
    frame::SandboxedFrame,
    image::ImageViewer,
    multi::MultiPlotViewer,
    pdf::PdfViewer,
    plotly::PlotlyViewer,
    spreadsheet::SpreadsheetViewer,
    svg::{starts_interactive, SvgViewer},
    table::TableViewer,
    text::TextViewer,
    PreviewKind,
};
use crate::{
    client::Client,
    components::{
        file_browser::IsFileBrowser,
        icon::{Icon, IconName},
        runs::format_bytes,
        Spinner,
    },
    configuration::Configuration,
    render_setting::{AutoRender, DEFAULT_AUTO_RENDER_BYTES},
    storage::IsStorage,
};

/// Bytes in a mebibyte, the unit of the size field of the auto-render setting.
const MEBIBYTE: f64 = 1024.0 * 1024.0;

/// Tooltip of the SVG "Interactive" switch: what the two modes mean.
const SVG_INTERACTIVE_HELP: &str = "Interactive runs the (otional) scripts inside this SVG file (tooltips, links, filters) in an isolated frame that cannot reach the application. Off, the file is shown as a plain picture, which is safe for every file.";

#[derive(Clone, PartialEq, Props)]
pub struct PreviewsProps {
    /// The listed project; its current folder decides which previews are shown
    pub project: Signal<ProjectResponse>,
}

/// Preview of everything renderable in the current folder, shown below the file browser, one card per file: every file a viewer knows (see [`PreviewKind`])
/// gets one, labelled from its `.mmdata` sidecar. Nothing is shown for a folder without renderable files.
/// What is rendered without a click follows the user's [`AutoRender`] choice, set in the header
/// of the section and remembered through the storage.
#[component]
pub fn Previews<F: IsFileBrowser + 'static>(props: PreviewsProps) -> Element {
    let mut storage = use_context::<Signal<F::Storage>>();
    let mut auto_render = use_signal(|| storage.read().auto_render().unwrap_or_default());

    let previews: Vec<(PathBuf, PreviewKind, Option<DirectoryViewerResponse>)> = {
        let project = props.project.read();
        project
            .files
            .iter()
            .filter_map(|name| {
                PreviewKind::from_file_name(name)
                    .map(|kind| (project.current.join(name), kind, None))
            })
            .chain(project.directories.iter().filter_map(|name| {
                let label = project.directory_viewers.get(name)?;
                let kind = PreviewKind::from_directory_viewer(&label.viewer)?;
                Some((project.current.join(name), kind, Some(label.clone())))
            }))
            .collect()
    };
    if previews.is_empty() {
        return rsx! {};
    }

    let choose = Callback::new(move |choice: AutoRender| {
        auto_render.set(choice);
        if let Err(error) = storage.write().set_auto_render(choice) {
            tracing::warn!("Failed to remember the auto-render choice: {error}");
        }
    });

    rsx! {
        section {
            class: "mt-3",
            div {
                class: "d-flex flex-wrap align-items-center mb-2",
                h2 { class: "h5 mb-0 me-auto", "Preview" }
                AutoRenderChoice { value: auto_render(), on_change: choose }
            }
            for (path, kind, label) in previews {
                if kind == PreviewKind::MultiPlot {
                    MultiPlotCard::<F::Storage> {
                        key: "{path.display()}",
                        project: props.project,
                        path: path.clone(),
                        label: label.clone(),
                    }
                } else {
                PreviewCard::<F> {
                    key: "{path.display()}",
                    project: props.project,
                    path: path.clone(),
                    kind,
                    auto_render: auto_render(),
                }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct MultiPlotCardProps {
    /// The listed project
    project: Signal<ProjectResponse>,
    /// The folder of plots, relative to the project
    path: PathBuf,
    /// Header and description from the folder's sidecar
    label: Option<DirectoryViewerResponse>,
}

/// Card of a folder of plots: header (from the sidecar, else the folder name), kind badge and
/// description above the multi viewer. It has no size or download (a folder has none) and is always rendered, because the listing it loads
/// is small; the auto-render setting governs files only.
#[component]
fn MultiPlotCard<S: IsStorage + 'static>(props: MultiPlotCardProps) -> Element {
    let name = props
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let header = props
        .label
        .as_ref()
        .and_then(|label| label.header.clone())
        .unwrap_or(name);
    let description = props
        .label
        .as_ref()
        .and_then(|label| label.description.clone());
    rsx! {
        div {
            class: "card mb-2",
            div {
                class: "card-body",
                div {
                    class: "d-flex align-items-center mb-2",
                    h3 { class: "h6 mb-0 me-2", "{header}" }
                    span { class: "badge text-bg-secondary", "{PreviewKind::MultiPlot.label()}" }
                }
                if let Some(description) = description {
                    p { class: "mb-2", "{description}" }
                }
                MultiPlotViewer::<S> {
                    project_id: props.project.read().id,
                    path: props.path.clone(),
                }
            }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct AutoRenderChoiceProps {
    /// The current choice
    value: AutoRender,
    /// Called with the new choice when the user changes it
    on_change: Callback<AutoRender>,
}

/// Selector for [`AutoRender`]: nothing, up to a size in MiB, or everything.
#[component]
fn AutoRenderChoice(props: AutoRenderChoiceProps) -> Element {
    let selected = match props.value {
        AutoRender::Nothing => "nothing",
        AutoRender::UpTo(_) => "up-to",
        AutoRender::Everything => "everything",
    };
    let limit = match props.value {
        AutoRender::UpTo(bytes) => bytes,
        _ => DEFAULT_AUTO_RENDER_BYTES,
    };
    let on_change = props.on_change;
    rsx! {
        div {
            class: "d-flex align-items-center",
            label {
                class: "form-label mb-0 me-2",
                r#for: "auto-render-choice",
                "Show automatically"
            }
            select {
                id: "auto-render-choice",
                class: "form-select form-select-sm w-auto",
                value: "{selected}",
                onchange: move |event| {
                    on_change.call(match event.value().as_str() {
                        "nothing" => AutoRender::Nothing,
                        "everything" => AutoRender::Everything,
                        _ => AutoRender::UpTo(limit),
                    });
                },
                option { value: "nothing", "Nothing" }
                option { value: "up-to", "Files up to" }
                option { value: "everything", "Everything" }
            }
            if selected == "up-to" {
                input {
                    class: "form-control form-control-sm ms-2",
                    style: "width: 6rem",
                    r#type: "number",
                    min: "0",
                    step: "0.5",
                    aria_label: "Largest file shown automatically, in MiB",
                    value: "{limit as f64 / MEBIBYTE}",
                    onchange: move |event| {
                        if let Ok(mebibytes) = event.value().parse::<f64>() {
                            if mebibytes >= 0.0 {
                                on_change.call(AutoRender::UpTo((mebibytes * MEBIBYTE) as u64));
                            }
                        }
                    },
                }
                span { class: "ms-1", "MiB" }
            }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct PreviewCardProps {
    /// The listed project
    project: Signal<ProjectResponse>,
    /// The file, relative to the project
    path: PathBuf,
    /// Which viewer the file gets
    kind: PreviewKind,
    /// Which files are rendered without a click
    auto_render: AutoRender,
}

/// What a card knows about its file once loaded.
#[derive(Clone, PartialEq)]
struct LoadedPreview {
    /// Size of the file in bytes
    size: u64,
    /// Header and description from the sidecar
    metadata: ProjectFileMetadataResponse,
}

/// One preview: header and description, kind and size, download, and the viewer if the file is
/// rendered (automatically per the setting, or after "Show").
#[component]
fn PreviewCard<F: IsFileBrowser + 'static>(props: PreviewCardProps) -> Element {
    let storage = use_context::<Signal<F::Storage>>();
    let config = use_context::<Signal<Configuration>>();
    // The user asked for this file although the setting would not render it
    let mut forced = use_signal(|| false);
    // Mode of an SVG file, see `SvgViewer`; unused by the other kinds
    let mut interactive = use_signal(|| starts_interactive(&props.path.to_string_lossy()));

    let loaded = use_resource({
        let path = props.path.clone();
        move || {
            let path = path.clone();
            async move {
                let jwt = storage
                    .read()
                    .jwt()
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| "Not logged in".to_string())?;
                let config = config.read().clone();
                let client = Client::new(config.base_url().to_string(), config.timeout());
                let id = props.project.read().id;
                let size = client
                    .projects()
                    .file_size(&jwt, id, &path)
                    .await
                    .map_err(|error| error.to_string())?;
                let Some(size) = size else {
                    return Ok(None);
                };
                let metadata = client
                    .projects()
                    .file_metadata(&jwt, id, &path)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok::<_, String>(metadata.map(|metadata| LoadedPreview {
                    size: size.size,
                    metadata,
                }))
            }
        }
    });

    let file_name = props
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let body = match &*loaded.read() {
        None => rsx! { Spinner {} },
        Some(Err(error)) => rsx! {
            div { class: "alert alert-danger mb-0", role: "alert", "Failed to load {file_name}: {error}" }
        },
        Some(Ok(None)) => rsx! {
            div { class: "text-muted", "File not ready yet." }
        },
        Some(Ok(Some(result))) => {
            let rendered = props.auto_render.should_render(result.size) || forced();
            let header = result.metadata.header.clone();
            let description = result.metadata.description.clone();
            let size = format_bytes(result.size);
            rsx! {
                div {
                    class: "d-flex align-items-center",
                    h3 { class: "h6 mb-0 me-2", "{header}" }
                    span { class: "badge text-bg-secondary me-2", "{props.kind.label()}" }
                    small { class: "text-muted me-auto", "{size}" }
                    if props.kind == PreviewKind::Svg {
                        div {
                            class: "form-check form-switch mb-0 ms-2",
                            title: SVG_INTERACTIVE_HELP,
                            input {
                                class: "form-check-input",
                                r#type: "checkbox",
                                role: "switch",
                                id: "interactive-{props.path.display()}",
                                checked: interactive(),
                                onchange: move |event| interactive.set(event.checked()),
                            }
                            label {
                                class: "form-check-label",
                                r#for: "interactive-{props.path.display()}",
                                "Interactive"
                            }
                        }
                    }
                    div {
                        class: "btn-group ms-2",
                        role: "group",
                        if !props.auto_render.should_render(result.size) {
                            button {
                                class: "btn btn-sm btn-outline-secondary",
                                r#type: "button",
                                onclick: move |_| forced.toggle(),
                                if forced() {
                                    Icon { name: IconName::EyeOff, class: "me-1" }
                                    "Hide"
                                } else {
                                    Icon { name: IconName::Eye, class: "me-1" }
                                    "Show"
                                }
                            }
                        }
                        F::PathOpen {
                            project: props.project,
                            reference: false,
                            path: props.path.clone(),
                        }
                        F::PathDownload {
                            project: props.project,
                            reference: false,
                            path: props.path.clone(),
                        }
                    }
                }
                if let Some(description) = description {
                    p { class: "mb-0 mt-1", "{description}" }
                }
                if rendered {
                    div {
                        class: "mt-2",
                        PreviewViewer::<F::Storage> {
                            kind: props.kind,
                            project_id: props.project.read().id,
                            path: props.path.clone(),
                            interactive: interactive(),
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div {
            class: "card mb-2",
            div { class: "card-body", {body} }
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct PreviewViewerProps {
    /// Which viewer to show
    kind: PreviewKind,
    /// The project the file belongs to
    project_id: i64,
    /// The file, relative to the project
    path: PathBuf,
    /// Whether an SVG file runs its script in a frame, see `SvgViewer`
    interactive: bool,
}

/// The viewer of a rendered file.
#[component]
fn PreviewViewer<S: IsStorage + 'static>(props: PreviewViewerProps) -> Element {
    match props.kind {
        PreviewKind::Image => rsx! {
            ImageViewer::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
            }
        },
        PreviewKind::Pdf => rsx! {
            PdfViewer::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
            }
        },
        PreviewKind::Text => rsx! {
            TextViewer::<S> { project_id: props.project_id, path: props.path.clone() }
        },
        PreviewKind::Svg => rsx! {
            SvgViewer::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
                interactive: props.interactive,
            }
        },
        PreviewKind::Html => rsx! {
            SandboxedFrame::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
                height: "40rem",
            }
        },
        PreviewKind::Table => rsx! {
            TableViewer::<S> { project_id: props.project_id, path: props.path.clone() }
        },
        PreviewKind::Spreadsheet => rsx! {
            SpreadsheetViewer::<S> { project_id: props.project_id, path: props.path.clone() }
        },
        PreviewKind::Plotly(version) => rsx! {
            PlotlyViewer::<S> {
                project_id: props.project_id,
                path: props.path.clone(),
                version,
            }
        },
        PreviewKind::MultiPlot => rsx! {
            MultiPlotViewer::<S> { project_id: props.project_id, path: props.path.clone() }
        },
    }
}
