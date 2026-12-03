use crate::components::icon::{Icon, IconName};
use dioxus::prelude::*;
use macworp_core::{
    requests::{EngineSwitch, ParameterValue},
    responses::{RunResponse, WorkflowIntegrationResponse},
    workflow_configuration::{
        engine::Engine,
        parameters::{parameter::IsParameter, Parameter},
        render::{apply_values_lenient, value_json},
    },
};
use thiserror::Error;

use crate::{
    client::Client,
    components::{
        projects::workflow_integrations::{
            GlobParameter, NumericParameter, PathParameter, SampleSheetParameter, TextParameter,
            ValueSelectParameter,
        },
        workflow_integrations::DynamicParameter,
        MarkdownHtml, Spinner,
    },
    configuration::Configuration,
    pages::workflow_integrations::edit::DisassambledWorkflowIntegration,
    parameter_arrangement,
    runtime_status::{engine_hint, ExecutionEnvironmentNote},
    storage::IsStorage,
};

#[derive(Debug, Error)]
pub enum Error<S: IsStorage> {
    #[error("Failed to fetch workflow integrations: {0}")]
    FetchWorkflowIntegrations(#[from] crate::client::Error),
    #[error("Not logged in")]
    NotLoggedIn,
    #[error("{0}")]
    Storage(S::Error),
}

/// Applies the values of the project's last run of `integration` to its dynamic parameters.
/// Without usable history (none yet, request failed) the stored defaults stay.
async fn with_history<S: IsStorage + 'static>(
    storage: Signal<S>,
    config: Signal<Configuration>,
    project_id: i64,
    mut integration: WorkflowIntegrationResponse,
) -> DisassambledWorkflowIntegration {
    let jwt = storage.read().jwt().ok().flatten();
    if let Some(jwt) = jwt {
        let config = config.read().clone();
        let last = Client::new(config.base_url().to_string(), config.timeout())
            .runs()
            .last(&jwt, project_id, Some(integration.id))
            .await;
        if let Ok(last) = last {
            apply_values_lenient(integration.configuration_mut(), &last.parameters);
        }
    }
    integration.into()
}

#[derive(Clone, PartialEq, Props)]
pub struct WorkflowStartDialogProps {
    /// Project the workflow is started on, its files can be picked for path parameters
    pub project_id: i64,
    pub is_open: ReadSignal<bool>,
    pub cancel_callback: Callback<(), ()>,
    pub start_callback: Callback<(i64, Vec<ParameterValue>, Vec<EngineSwitch>), ()>,
    /// The failed or cancelled run being resumed, `None` for a normal start. The dialog then
    /// opens on that run's workflow with its values filled in, without a workflow choice.
    pub resume: ReadSignal<Option<RunResponse>>,
}

/// Dialog for selecting a workflow integration to start and previewing its dynamic parameters.
///
/// # Arguments
/// * `is_open` - A signal that indicates whether the dialog is open or not
/// * `cancel_callback` - The callback to call when the dialog is closed without starting
/// * `start_callback` - The callback to call with the selected workflow's id, the entered dynamic parameter values and the engine switches (trace, report, ...) the user chose, when the user confirms
/// * `resume` - The run being resumed, if any: its workflow is preselected with its values and the dialog says so
///
#[component]
pub fn WorkflowStartDialog<S: IsStorage + 'static>(props: WorkflowStartDialogProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();

    let mut selected: Signal<Option<DisassambledWorkflowIntegration>> = use_signal(|| None);
    // Engine switch choices for the selected workflow, by switch name
    let mut switches: Signal<std::collections::BTreeMap<&'static str, bool>> =
        use_signal(Default::default);

    use_effect(move || {
        if *props.is_open.read() {
            selected.set(None);
        }
    });

    let mut workflow_integrations: Resource<Result<Vec<WorkflowIntegrationResponse>, Error<S>>> =
        use_resource(move || async move {
            let jwt = storage
                .read()
                .jwt()
                .map_err(Error::Storage)?
                .ok_or(Error::NotLoggedIn)?;

            let config = config.read().clone();

            Client::new(config.base_url().to_string(), config.timeout())
                .workflow_integrations()
                .workflow_integrations(&jwt, false)
                .await
                .map_err(Error::FetchWorkflowIntegrations)
        });

    // Preselect the workflow of the last run once the dialog is open and the list is loaded.
    // A manual choice made meanwhile wins.
    use_effect(move || {
        if !*props.is_open.read() {
            return;
        }
        let integrations = match &*workflow_integrations.read() {
            Some(Ok(integrations)) => integrations.clone(),
            _ => return,
        };
        spawn(async move {
            // Resuming: the run's own workflow, its values come from the history (the run is the
            // newest of the project, so it is the last run of its workflow)
            let resumed = props.resume.peek().clone();
            if let Some(run) = resumed {
                if let Some(integration) = integrations
                    .into_iter()
                    .find(|i| Some(i.id) == run.workflow_id)
                {
                    let prefilled =
                        with_history(storage, config, props.project_id, integration).await;
                    if selected.peek().is_none() {
                        switches.write().clear();
                        selected.set(Some(prefilled));
                    }
                }
                return;
            }
            let jwt = storage.read().jwt().ok().flatten();
            let Some(jwt) = jwt else { return };
            let client_config = config.read().clone();
            let last = Client::new(
                client_config.base_url().to_string(),
                client_config.timeout(),
            )
            .runs()
            .last(&jwt, props.project_id, None)
            .await;
            let Some(integration) = last
                .ok()
                .and_then(|l| integrations.into_iter().find(|i| i.id == l.workflow_id))
                .filter(|i| engine_hint(i.configuration().engine()).is_none())
            else {
                return;
            };
            let prefilled = with_history(storage, config, props.project_id, integration).await;
            if selected.peek().is_none() {
                selected.set(Some(prefilled));
            }
        });
    });

    let modal_class = use_memo(move || {
        props
            .is_open
            .read()
            .then(|| "modal show")
            .unwrap_or("modal")
            .to_string()
    });

    let modal_style = use_memo(move || {
        props
            .is_open
            .read()
            .then(|| "display: block;")
            .unwrap_or("display: none;")
            .to_string()
    });

    rsx! {
        div {
            class: modal_class,
            tabindex: "-1",
            style: modal_style,
            div {
                class: "modal-dialog modal-dialog-scrollable",
                // wide enough for sample sheet grids
                style: "max-width: min(95vw, 1800px);",
                div {
                    class: "modal-content",
                    div {
                        class: "modal-header",
                        h5 {
                            class: "modal-title",
                            if let Some(run) = props.resume.read().as_ref() {
                                "Resume run #{run.id}"
                            } else {
                                "Start workflow"
                            }
                            if let Some(integration) = &*selected.read() {
                                ": "
                                strong { "{integration.inner().name}" }
                            }
                        }
                        button {
                            r#type: "button",
                            class: "btn-close",
                            aria_label: "Close",
                            onclick: move |_| props.cancel_callback.call(())
                        }
                    }
                    div {
                        class: "modal-body",
                        if props.resume.read().is_some() {
                            div { class: "alert alert-info",
                                "The values below are those of the run you resume. Correct them if \
                                 they caused the failure. The engine reuses what the run already \
                                 finished and reruns tasks whose inputs changed. The workflow reads \
                                 the same reference data as at the start of that run."
                            }
                        }
                        match &*selected.read() {
                            None => rsx! {
                                match &*workflow_integrations.read() {
                                    Some(Ok(integrations)) => rsx! {
                                        div {
                                            class: "list-group",
                                            for integration in integrations {
                                                {
                                                    let hint = engine_hint(integration.configuration().engine());
                                                    rsx! {
                                                button {
                                                    r#type: "button",
                                                    class: if hint.is_some() { "list-group-item list-group-item-action disabled" } else { "list-group-item list-group-item-action" },
                                                    disabled: hint.is_some(),
                                                    title: hint.clone(),
                                                    onclick: {
                                                        let integration = integration.clone();
                                                        move |_| {
                                                            let integration = integration.clone();
                                                            spawn(async move {
                                                                let prefilled = with_history(
                                                                    storage,
                                                                    config,
                                                                    props.project_id,
                                                                    integration,
                                                                )
                                                                .await;
                                                                selected.set(Some(prefilled));
                                                            });
                                                        }
                                                    },
                                                    "{integration.name}"
                                                    if let Some(hint) = &hint {
                                                        small { class: "d-block text-muted", "{hint}" }
                                                    }
                                                }
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    Some(Err(err)) => rsx! {
                                        div {
                                            class: "alert alert-danger",
                                            ondoubleclick: move |_| workflow_integrations.restart(),
                                            "{err}"
                                        }
                                    },
                                    None => rsx! {
                                        Spinner {}
                                    },
                                }
                            },
                            Some(integration) => rsx! {
                                ExecutionEnvironmentNote {
                                    engine: integration.inner().configuration.engine().clone(),
                                }
                                if !integration.inner().description_html.is_empty() {
                                    MarkdownHtml { html: integration.inner().description_html.clone() }
                                }
                                for section in parameter_arrangement::sections(integration.dynamic_parameters(), |parameter| matches!(*parameter.read(), Parameter::Group(_))) {
                                    {
                                        let header = match &*integration.dynamic_parameters()[section.start].read() {
                                            Parameter::Group(group) => Some((group.label().to_string(), group.desc().to_string())),
                                            _ => None,
                                        };
                                        let cards_start = if header.is_some() { section.start + 1 } else { section.start };
                                        let parameters = integration.dynamic_parameters()[cards_start..section.end].to_vec();
                                        rsx! {
                                            ParameterGroup {
                                                key: "{section.start}",
                                                title: header.as_ref().map(|(title, _)| title.clone()),
                                                desc: header.map(|(_, desc)| desc).unwrap_or_default(),
                                                count: parameters.len(),
                                                for (offset, parameter) in parameters.into_iter().enumerate() {
                                                    {
                                                        let parameter_idx = cards_start + offset;
                                                                            match &*parameter.read() {
                                                                                Parameter::Float(_) => rsx! {
                                                                                    NumericParameter<DynamicParameter, f64> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx
                                                                                    },
                                                                                },
                                                                                Parameter::Glob(_) => rsx! {
                                                                                    GlobParameter<DynamicParameter> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx
                                                                                    },
                                                                                },
                                                                                Parameter::Integer(_) => rsx! {
                                                                                    NumericParameter<DynamicParameter, i64> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx
                                                                                    },
                                                                                },
                                                                                Parameter::Text(_) => rsx! {
                                                                                    TextParameter<DynamicParameter> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx
                                                                                    },
                                                                                },
                                                                                Parameter::Path(_) => rsx! {
                                                                                    PathParameter<DynamicParameter, S> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx,
                                                                                        project_id: props.project_id,
                                                                                    },
                                                                                },
                                                                                Parameter::ValueSelect(_) => rsx! {
                                                                                    ValueSelectParameter<DynamicParameter> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx
                                                                                    },
                                                                                },
                                                                                Parameter::SampleSheet(_) => rsx! {
                                                                                    SampleSheetParameter<DynamicParameter, S> {
                                                                                        parameter: parameter,
                                                                                        parameter_idx,
                                                                                        project_id: props.project_id,
                                                                                        workflow_id: integration.inner().id,
                                                                                    },
                                                                                },
                                                                                Parameter::Group(_) => rsx! {},
                                                                            }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                EngineSwitches {
                                    engine: integration.inner().configuration.engine().clone(),
                                    set: integration
                                        .engine_parameters()
                                        .iter()
                                        .map(|parameter| parameter.read().name().to_string())
                                        .collect::<Vec<_>>(),
                                    switches,
                                }
                            },
                        }
                    }
                    div {
                        class: "modal-footer",
                        if selected.read().is_some() && props.resume.read().is_none() {
                            button {
                                r#type: "button",
                                class: "btn btn-secondary",
                                onclick: move |_| selected.set(None),
                                Icon { name: IconName::ArrowLeft, class: "me-1" }
                                "Back"
                            }
                        }
                        button {
                            r#type: "button",
                            class: "btn btn-secondary",
                            onclick: move |_| props.cancel_callback.call(()),
                            "Close"
                        }
                        button {
                            r#type: "button",
                            class: "btn btn-primary",
                            disabled: selected.read().is_none(),
                            onclick: move |_| {
                                if let Some(integration) = &*selected.read() {
                                    let values = integration
                                        .dynamic_parameters()
                                        .iter()
                                        .filter(|parameter| !matches!(&*parameter.read(), Parameter::Group(_)))
                                        .map(|parameter| {
                                            let parameter = parameter.read();
                                            ParameterValue {
                                                name: parameter.name().to_string(),
                                                value: value_json(&parameter),
                                            }
                                        })
                                        .collect();
                                    let engine_switches = integration
                                        .inner()
                                        .configuration
                                        .engine()
                                        .user_switches()
                                        .map(|spec| EngineSwitch {
                                            name: spec.name.to_string(),
                                            enabled: switches
                                                .read()
                                                .get(spec.name)
                                                .copied()
                                                .unwrap_or_else(|| is_set(integration, spec.name)),
                                        })
                                        .collect();
                                    props.start_callback.call((integration.inner().id, values, engine_switches));
                                }
                            },
                            Icon { name: IconName::Play, class: "me-1" }
                            if props.resume.read().is_some() { "Resume" } else { "Start" }
                        }
                    }
                }
            }
        }
    }
}

/// Props of [`ParameterGroup`]
#[derive(Clone, PartialEq, Props)]
struct ParameterGroupProps {
    /// Title of the group, `None` for the parameters before the first group (shown without frame)
    title: Option<String>,
    /// Description shown under the title
    desc: String,
    /// Number of parameters inside, shown while collapsed
    count: usize,
    /// The parameters of the group
    children: Element,
}

/// Frame around the parameters of one group with a collapse toggle; parameters without a group
/// are shown as they are. Folded parameters keep their values.
#[component]
fn ParameterGroup(props: ParameterGroupProps) -> Element {
    let mut collapsed = use_signal(|| false);
    let Some(title) = props.title else {
        return rsx! { {props.children} };
    };
    rsx! {
        div {
            class: "card border-primary mb-3",
            div {
                class: "card-header d-flex align-items-center",
                role: "button",
                onclick: move |_| collapsed.toggle(),
                Icon { name: if collapsed() { IconName::ChevronRight } else { IconName::ChevronDown }, class: "me-2" }
                strong { class: "me-auto", "{title}" }
                if collapsed() {
                    span { class: "badge text-bg-secondary", "{props.count} parameter(s)" }
                }
            }
            if !collapsed() {
                div {
                    class: "card-body",
                    if !props.desc.is_empty() {
                        small { class: "d-block form-text text-muted mb-2", "{props.desc}" }
                    }
                    {props.children}
                }
            }
        }
    }
}

/// Whether the workflow sets the engine parameter `name` (a switch that is on).
///
/// # Arguments
/// * `integration` - the selected workflow
/// * `name` - name of the engine parameter
fn is_set(integration: &DisassambledWorkflowIntegration, name: &str) -> bool {
    integration
        .engine_parameters()
        .iter()
        .any(|parameter| parameter.read().name() == name)
}

/// Checkboxes for the engine switches users may turn on or off for one run (trace, report,
/// timeline, task graph, printed commands; `Engine::user_switches`), preset to what the workflow
/// sets. Everything else about the engine is up to those who edit the workflow. Shows nothing
/// for engines without such switches.
///
/// # Arguments
/// * `engine` - engine of the selected workflow
/// * `set` - names of the engine parameters the workflow sets
/// * `switches` - choices made so far by switch name, a name missing means "as the workflow
///   has it"; read by the dialog when the run starts
#[component]
fn EngineSwitches(
    engine: Engine,
    set: Vec<String>,
    mut switches: Signal<std::collections::BTreeMap<&'static str, bool>>,
) -> Element {
    // Folded by default: most runs need none of them
    let mut collapsed = use_signal(|| true);
    let specs: Vec<_> = engine.user_switches().collect();
    if specs.is_empty() {
        return rsx! {};
    }
    rsx! {
        div {
            class: "card mb-3",
            div {
                class: "card-header d-flex align-items-center",
                role: "button",
                onclick: move |_| collapsed.toggle(),
                Icon { name: if collapsed() { IconName::ChevronRight } else { IconName::ChevronDown }, class: "me-2" }
                strong { class: "me-auto", "Run options (advanced)" }
                if collapsed() {
                    span { class: "badge text-bg-secondary", "{specs.len()} option(s)" }
                }
            }
            if !collapsed() {
              div {
                class: "card-body",
                for spec in specs {
                    {
                        let checked = switches
                            .read()
                            .get(spec.name)
                            .copied()
                            .unwrap_or_else(|| set.iter().any(|name| name == spec.name));
                        rsx! {
                            div {
                                key: "{spec.name}",
                                class: "form-check",
                                input {
                                    class: "form-check-input",
                                    r#type: "checkbox",
                                    id: "run-switch-{spec.name}",
                                    checked,
                                    onchange: move |event| {
                                        switches.write().insert(spec.name, event.checked());
                                    },
                                }
                                label {
                                    class: "form-check-label",
                                    r#for: "run-switch-{spec.name}",
                                    "{spec.description}"
                                }
                            }
                        }
                    }
                }
            }
            }
        }
    }
}
