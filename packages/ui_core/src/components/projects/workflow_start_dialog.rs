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
        collapsible::Collapsible,
        modal::{Modal, ModalSize},
        projects::workflow_integrations::{
            GlobParameter, NumericParameter, PathParameter, SampleSheetParameter, TextParameter,
            ValueSelectParameter,
        },
        workflow_integrations::DynamicParameter,
        MarkdownHtml, OwnerlessBadge, Spinner,
    },
    configuration::Configuration,
    pages::workflow_integrations::edit::DisassambledWorkflowIntegration,
    parameter_arrangement,
    runtime_status::{
        restricted_runtimes_line, workflow_hint, EngineAvailability, ExecutionEnvironmentNote,
    },
    sharing::SharingEnabled,
    storage::IsStorage,
    workflow_filter::{engines_present, filter_workflows, runtimes_present, START_FILTER},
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

    // Workflow of the project's last run, marked in the list
    let mut last_run: Signal<Option<i64>> = use_signal(|| None);
    // Workflow the user just came back from with "Back", kept in view even if the filter hides it
    let mut previous: Signal<Option<i64>> = use_signal(|| None);

    use_effect(move || {
        if *props.is_open.read() {
            selected.set(None);
            previous.set(None);
        }
    });

    // Focus the search field when the list is shown in an open dialog
    use_effect(move || {
        if *props.is_open.read() && selected.read().is_none() {
            let _ = document::eval(
                "setTimeout(() => document.getElementById('start-workflow-search')?.focus(), 50)",
            );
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
            let last = last.ok();
            last_run.set(last.as_ref().map(|l| l.workflow_id));
            let Some(integration) = last
                .and_then(|l| integrations.into_iter().find(|i| i.id == l.workflow_id))
                .filter(|i| {
                    workflow_hint(
                        i.configuration().engine(),
                        i.configuration().container_runtimes(),
                    )
                    .is_none()
                })
            else {
                return;
            };
            let prefilled = with_history(storage, config, props.project_id, integration).await;
            if selected.peek().is_none() {
                selected.set(Some(prefilled));
            }
        });
    });

    rsx! {
        Modal {
            is_open: props.is_open,
            on_close: props.cancel_callback,
            size: ModalSize::Lg,
            wide: true,
            scrollable: true,
            title: rsx! {
                            if let Some(run) = props.resume.read().as_ref() {
                                "Resume run #{run.id}"
                            } else {
                                "Start workflow"
                            }
                            if let Some(integration) = &*selected.read() {
                                ": "
                                strong { "{integration.inner().name}" }
                            }
            },
            footer: rsx! {
                        if selected.read().is_some() && props.resume.read().is_none() {
                            button {
                                r#type: "button",
                                class: "btn btn-secondary",
                                onclick: move |_| {
                                    // Remembered only when the filter in place hides it, so the list can say why
                                    let hidden_by_filter = selected
                                        .read()
                                        .as_ref()
                                        .filter(|i| !START_FILTER.read().matches(i.inner()))
                                        .map(|i| i.inner().id);
                                    previous.set(hidden_by_filter);
                                    selected.set(None);
                                },
                                Icon { name: IconName::ArrowLeft, class: "me-1" }
                                "Back"
                            }
                        }
                        button {
                            r#type: "button",
                            class: "btn btn-secondary",
                            onclick: move |_| props.cancel_callback.call(()),
                            "Cancel"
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
            },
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
                                        WorkflowList {
                                            integrations: integrations.clone(),
                                            last_run: last_run(),
                                            previous: previous(),
                                            filter_changed: move |_| previous.set(None),
                                            pick: move |integration: WorkflowIntegrationResponse| {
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
                                            },
                                        }
                                    },
                                    Some(Err(err)) => rsx! {
                                        div {
                                            class: "alert alert-danger",
                                            role: "alert",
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
                                if let Some(line) = restricted_runtimes_line(integration.inner().configuration.container_runtimes()) {
                                    p { class: "small text-muted", "{line}" }
                                }
                                if !integration.inner().description_html.is_empty() {
                                    MarkdownHtml { html: integration.inner().description_html.clone() }
                                }
                                if let Some(email) = integration.inner().configuration.contact_email() {
                                    p {
                                        class: "small text-muted",
                                        "Questions about this workflow: "
                                        if let Some(name) = integration.inner().configuration.contact_name() {
                                            "{name}, "
                                        }
                                        a { href: "mailto:{email}", "{email}" }
                                    }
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
    let specs: Vec<_> = engine.user_switches().collect();
    if specs.is_empty() {
        return rsx! {};
    }
    // Folded by default: most runs need none of them
    rsx! {
        Collapsible {
            title: "Run options (advanced)",
            summary: format!("{} option(s)", specs.len()),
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

/// Props of [`WorkflowList`]
#[derive(Clone, PartialEq, Props)]
struct WorkflowListProps {
    /// Every workflow the user may start, unfiltered
    integrations: Vec<WorkflowIntegrationResponse>,
    /// Workflow of the project's last run, marked "last run" and outlined
    last_run: Option<i64>,
    /// Workflow the user came back from with "Back"; a note names it when the filter hides it
    /// (not for the last run's workflow, which is merely marked while it matches)
    previous: Option<i64>,
    /// Called with the workflow the user picked
    pick: Callback<WorkflowIntegrationResponse>,
    /// Called when the user edits the filter, which retires the "hidden by filter" note
    filter_changed: Callback<()>,
}

/// The list view of the start dialog: search field, engine chips and one card per workflow that
/// passes the filter ([`START_FILTER`], remembered for the session). Workflows of an engine that
/// cannot run here are listed but disabled with the reason.
///
/// # Arguments
/// * `integrations` - every workflow the user may start
/// * `last_run` - id of the last run's workflow
/// * `previous` - id of the workflow the user just came back from
/// * `pick` - the callback receiving the chosen workflow
/// * `filter_changed` - called whenever the user edits the filter
#[component]
fn WorkflowList(props: WorkflowListProps) -> Element {
    let sharing = SharingEnabled::from_context().is_enabled();
    let availability = try_use_context::<EngineAvailability>();
    let runtime_choices = runtimes_present(
        availability
            .and_then(|availability| availability.response.read().clone())
            .as_ref(),
    );
    let filter = START_FILTER.read().clone();
    let visible = filter_workflows(&props.integrations, &filter);
    // The workflow the user just came back from, when the filter hides it. The last run's workflow
    // is not announced: it is only marked in the list while it matches.
    let hidden = props
        .previous
        .and_then(|id| props.integrations.iter().find(|i| i.id == id))
        .filter(|item| !filter.matches(item));
    // Workflows Enter in the search field can pick: only when exactly one is startable
    let startable: Vec<WorkflowIntegrationResponse> = visible
        .iter()
        .filter(|item| {
            workflow_hint(
                item.configuration().engine(),
                item.configuration().container_runtimes(),
            )
            .is_none()
        })
        .map(|item| (*item).clone())
        .collect();
    rsx! {
        // Arrow keys move between the search field and the startable cards
        div {
            onkeydown: move |event| {
                let step = match event.key() {
                    Key::ArrowDown => 1,
                    Key::ArrowUp => -1,
                    _ => return,
                };
                event.prevent_default();
                let _ = document::eval(&format!(
                    "const items = [...document.querySelectorAll('#start-workflow-search, #start-workflow-list button:not(:disabled)')]; \
                     const at = items.indexOf(document.activeElement); \
                     items[Math.min(items.length - 1, Math.max(0, at + ({step})))]?.focus();"
                ));
            },
        input {
            r#type: "search",
            id: "start-workflow-search",
            "data-autofocus": "true",
            class: "form-control mb-2",
            placeholder: "Search name or description…",
            aria_label: "Search workflows by name or description",
            autocomplete: "off",
            value: "{filter.query}",
            oninput: move |event| {
                START_FILTER.write().query = event.value();
                props.filter_changed.call(());
            },
            onkeydown: move |event| {
                if event.key() == Key::Enter && startable.len() == 1 {
                    props.pick.call(startable[0].clone());
                }
            },
        }
        div {
            class: "d-flex flex-wrap gap-2 mb-3",
            for engine in engines_present(&props.integrations) {
                {
                    let active = filter.has_engine(&engine);
                    let toggled = engine.clone();
                    rsx! {
                        button {
                            key: "{engine}",
                            r#type: "button",
                            class: if active { "btn btn-sm rounded-pill btn-primary" } else { "btn btn-sm rounded-pill btn-outline-secondary" },
                            aria_pressed: "{active}",
                            onclick: move |_| {
                                START_FILTER.write().toggle_engine(&toggled);
                                props.filter_changed.call(());
                            },
                            "{engine}"
                        }
                    }
                }
            }
        }
        // Container engines: only worth a choice when the workers offer more than one
        if runtime_choices.len() > 1 {
            Collapsible {
                title: "Advanced",
                summary: (!filter.runtimes.is_empty()).then(|| format!("{} filter(s)", filter.runtimes.len())),
                div { class: "form-label", "Show workflows that can run on the container engine:" }
                for runtime in runtime_choices.iter().copied() {
                    {
                        let id = format!("start-filter-runtime-{runtime}");
                        rsx! {
                            div {
                                key: "{runtime}",
                                class: "form-check",
                                input {
                                    class: "form-check-input",
                                    r#type: "checkbox",
                                    id: "{id}",
                                    checked: filter.has_runtime(runtime),
                                    onchange: move |_| {
                                        START_FILTER.write().toggle_runtime(runtime);
                                        props.filter_changed.call(());
                                    },
                                }
                                label {
                                    class: "form-check-label",
                                    r#for: "{id}",
                                    "{runtime.display_name()}"
                                }
                            }
                        }
                    }
                }
                div { class: "form-text", "Nothing ticked shows every workflow." }
            }
        }
        if props.integrations.is_empty() {
            p { class: "text-muted text-center my-4", "No workflows available." }
        } else if visible.is_empty() {
            div {
                class: "text-center my-4",
                p { class: "text-muted", "No workflow matches" }
                button {
                    r#type: "button",
                    class: "btn btn-sm btn-secondary",
                    onclick: move |_| {
                        START_FILTER.write().clear();
                        props.filter_changed.call(());
                    },
                    "Clear filters"
                }
            }
        } else {
            div {
                id: "start-workflow-list",
                class: "list-group gap-2",
                for integration in visible {
                    {
                        let hint = workflow_hint(integration.configuration().engine(), integration.configuration().container_runtimes());
                        let is_last = props.last_run == Some(integration.id);
                        let excerpt = integration.description_excerpt();
                        let class = format!(
                            "list-group-item list-group-item-action rounded border {}{}",
                            if is_last { "border-primary border-2" } else { "" },
                            if hint.is_some() { " disabled" } else { "" },
                        );
                        rsx! {
                            button {
                                key: "{integration.id}",
                                r#type: "button",
                                class,
                                disabled: hint.is_some(),
                                title: hint.clone(),
                                onclick: {
                                    let integration = integration.clone();
                                    move |_| props.pick.call(integration.clone())
                                },
                                div {
                                    class: "d-flex justify-content-between",
                                    strong { "{integration.name}" }
                                    if is_last {
                                        small { "last run" }
                                    }
                                }
                                div {
                                    class: "d-flex align-items-center gap-2",
                                    span { class: "badge text-bg-primary", "{integration.configuration().engine()}" }
                                    if hint.is_some() {
                                        span { class: "badge text-bg-warning", "unavailable" }
                                    }
                                    if sharing {
                                        if integration.ownerless {
                                            OwnerlessBadge {}
                                        } else if !integration.owner_username.is_empty() {
                                            span { class: "badge text-bg-light", "owner: {integration.owner_username}" }
                                        }
                                    }
                                    if !excerpt.is_empty() {
                                        small { class: "text-muted text-truncate", "{excerpt}" }
                                    }
                                }
                                if let Some(hint) = &hint {
                                    small { class: "d-block", "{hint}" }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(item) = hidden {
            div {
                class: "alert alert-info d-flex align-items-center justify-content-between mt-3 mb-0",
                span { "Hidden by filter: ", strong { "{item.name}" } }
                button {
                    r#type: "button",
                    class: "btn btn-sm btn-secondary",
                    onclick: move |_| {
                        START_FILTER.write().clear();
                        props.filter_changed.call(());
                    },
                    "Show"
                }
            }
        }
        }
    }
}
