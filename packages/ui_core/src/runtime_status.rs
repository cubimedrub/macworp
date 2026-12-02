use crate::components::icon::{Icon, IconName};
use dioxus::prelude::*;
use macworp_core::{
    responses::EnginesResponse,
    workflow_configuration::engine::{Engine, ExecutionHost},
};

pub use macworp_core::runtime_status::{
    MemoryFix, RuntimeEntry, RuntimeState, RuntimeStatus, SleepStatus, StatusCheck, StatusLevel,
};

/// Short tag of a check result.
///
/// # Arguments
/// * `level` - outcome of the check
fn level_tag(level: StatusLevel) -> &'static str {
    match level {
        StatusLevel::Ok => "ok",
        StatusLevel::Warn => "warn",
        StatusLevel::Fail => "FAIL",
    }
}

/// Bootstrap class of the badge for a check result.
///
/// # Arguments
/// * `level` - outcome of the check
fn level_badge_class(level: StatusLevel) -> &'static str {
    match level {
        StatusLevel::Ok => "text-bg-success",
        StatusLevel::Warn => "text-bg-warning",
        StatusLevel::Fail => "text-bg-danger",
    }
}

/// Hint why `engine` cannot run, `None` if it can or the platform provides no runtime status.
/// Reactive: follows refreshes of the status.
pub fn engine_hint(engine: &Engine) -> Option<String> {
    if let Some(handle) = try_consume_context::<RuntimeStatusHandle>() {
        let hint = handle.status.read().engine_hint(engine);
        return hint;
    }
    let availability = try_consume_context::<EngineAvailability>()?;
    let response = availability.response.read();
    worker_engine_hint(response.as_ref()?, engine)
}

/// Why no worker can run `engine`, `None` if one can.
///
/// # Arguments
/// * `response` - engine availability reported by the backend
/// * `engine` - engine to check
pub fn worker_engine_hint(response: &EnginesResponse, engine: &Engine) -> Option<String> {
    if !response.unavailable.contains(engine) {
        None
    } else if response.workers_online == 0 {
        Some("No worker online".to_string())
    } else {
        Some(format!("No online worker can run {engine} workflows"))
    }
}

/// Engine availability of the workers behind a remote backend (web). Provided as context by the
/// layout when the platform has no [`RuntimeStatusHandle`]; `None` until the first answer.
#[derive(Clone, Copy)]
pub struct EngineAvailability {
    pub response: Signal<Option<EnginesResponse>>,
}

/// Provided as context by platforms that run workflows locally (desktop). `RuntimeStatusBar`
/// renders nothing without it.
#[derive(Clone, Copy)]
pub struct RuntimeStatusHandle {
    pub status: Signal<RuntimeStatus>,
    pub refreshing: Signal<bool>,
    /// Re-runs the check and updates `status`
    pub refresh: Callback<()>,
    /// Starts the stopped container engine of the named runtime (`RuntimeEntry::name`); the
    /// platform refreshes `status` afterwards
    pub start_engine: Callback<String>,
    /// Name of the runtime whose engine is starting (this takes a while), `None` otherwise
    pub starting: Signal<Option<String>>,
    /// Why the engine did not start, `None` otherwise
    pub start_error: Signal<Option<String>>,
    /// Sets the memory of the container VM (mebibytes) and restarts it; the platform refreshes
    /// `status` afterwards
    pub adjust_memory: Callback<u64>,
    /// An adjustment is running: the engine is restarting, this takes a while
    pub adjusting: Signal<bool>,
    /// Why the last adjustment did not work, `None` otherwise
    pub adjust_error: Signal<Option<String>>,
    /// Whether the computer is kept awake for the running workflows; the platform keeps it
    /// current while workflows run
    pub sleep: Signal<SleepStatus>,
}

#[component]
pub fn RuntimeStatusBar() -> Element {
    let mut details_open = use_signal(|| false);
    let Some(handle) = try_use_context::<RuntimeStatusHandle>() else {
        return rsx! {};
    };

    let status = handle.status.read().clone();
    let level = status.level();
    let label = status.label();
    let refreshing = *handle.refreshing.read();
    let sleep = *handle.sleep.read();

    rsx! {
        div {
            class: "runtime-status-bar d-flex flex-row align-items-center gap-2 px-2 py-1 border-top",
            button {
                r#type: "button",
                class: "badge border-0 {level_badge_class(level)}",
                title: "Show container runtime details",
                onclick: move |_| details_open.set(true),
                "{label}"
            }
            if let Some(warning) = sleep.warning() {
                span {
                    class: if sleep == SleepStatus::KeepingAwake { "badge text-bg-info" } else { "badge text-bg-warning" },
                    title: "{warning}",
                    role: "status",
                    Icon { name: IconName::Moon, class: "me-1" }
                    if sleep == SleepStatus::KeepingAwake {
                        "Keeping awake"
                    } else {
                        "Do not let the computer sleep"
                    }
                }
            }
            button {
                r#type: "button",
                class: "btn btn-sm btn-outline-secondary",
                title: "Check container runtime again",
                disabled: refreshing,
                onclick: move |_| handle.refresh.call(()),
                if refreshing {
                    span { class: "spinner-border spinner-border-sm", role: "status" }
                } else {
                    Icon { name: IconName::Refresh }
                }
            }
        }

        div {
            class: if *details_open.read() { "modal show" } else { "modal" },
            style: if *details_open.read() { "display: block;" } else { "display: none;" },
            tabindex: "-1",
            div {
                class: "modal-dialog modal-lg",
                div {
                    class: "modal-content",
                    div {
                        class: "modal-header",
                        h5 { class: "modal-title", "Container runtime" }
                        button {
                            r#type: "button",
                            class: "btn-close",
                            aria_label: "Close",
                            onclick: move |_| details_open.set(false),
                        }
                    }
                    div {
                        class: "modal-body",
                        if !status.unavailable_engines.is_empty() {
                            p {
                                class: "mb-2",
                                strong { "Unavailable engines: " }
                                {status.unavailable_engines.iter().map(|e| e.to_string()).collect::<Vec<_>>().join(", ")}
                            }
                        }
                        RuntimeList {}
                        if status.memory_fix.is_some() && status.checks.iter().any(|c| c.name == "memory" && c.level == StatusLevel::Warn) {
                            p {
                                class: "alert alert-warning",
                                "Workflows with larger tasks need more memory than the container engine has. You can raise it under Settings."
                            }
                        }
                        ul {
                            class: "list-unstyled mb-0",
                            // Two runtimes report the same check names: the position is part of the key
                            for (index, check) in status.checks.iter().enumerate() {
                                li {
                                    key: "{index}-{check.name}",
                                    span { class: "badge me-2 {level_badge_class(check.level)}", "{level_tag(check.level)}" }
                                    strong { "{check.name}: " }
                                    "{check.message}"
                                }
                            }
                        }
                    }
                    div {
                        class: "modal-footer",
                        button {
                            r#type: "button",
                            class: "btn btn-secondary",
                            onclick: move |_| details_open.set(false),
                            "Close"
                        }
                    }
                }
            }
        }
    }
}

/// Every container runtime the check looked for with its state in plain words, and a button to
/// start each stopped one, also while another runtime works. Renders nothing without a
/// [`RuntimeStatusHandle`] or without entries.
#[component]
pub fn RuntimeList() -> Element {
    let Some(handle) = try_use_context::<RuntimeStatusHandle>() else {
        return rsx! {};
    };
    let status = handle.status.read().clone();
    if status.runtimes.is_empty() {
        return rsx! {};
    }
    let starting = handle.starting.read().clone();
    let error = handle.start_error.read().clone();
    let nothing_works = !status.ok;
    rsx! {
        if nothing_works && status.runtimes.iter().any(|entry| entry.state == RuntimeState::Stopped) {
            div {
                class: "alert alert-warning",
                role: "alert",
                h6 { class: "alert-heading", "The container engine is not running" }
                "Workflows cannot run until it is started."
            }
        }
        ul {
            class: "list-unstyled",
            for entry in status.runtimes.iter() {
                li {
                    key: "{entry.name}",
                    class: "mb-2",
                    span { class: "badge me-2 {state_badge_class(&entry.state)}", "{state_tag(&entry.state)}" }
                    strong { "{entry.name}: " }
                    "{entry.detail}"
                    if let Some(offer) = entry.start_offer.clone() {
                        div {
                            class: "mt-1",
                            small { class: "d-block text-muted", "{offer.impact}" }
                            button {
                                r#type: "button",
                                class: "btn btn-sm btn-warning mt-1",
                                disabled: starting.is_some(),
                                onclick: {
                                    let name = entry.name.clone();
                                    move |_| handle.start_engine.call(name.clone())
                                },
                                if starting.as_deref() == Some(entry.name.as_str()) {
                                    span { class: "spinner-border spinner-border-sm me-2", role: "status" }
                                    "Starting..."
                                } else {
                                    "Start {offer.name}"
                                }
                            }
                        }
                    }
                    if entry.state == RuntimeState::NotInstalled {
                        if let Some(url) = entry.install_url() {
                            " "
                            a { href: "{url}", target: "_blank", rel: "noopener noreferrer", "How to install" }
                        }
                    }
                }
            }
        }
        if let Some(message) = error {
            p { class: "text-danger", "{message}" }
        }
    }
}

/// Badge colour of a runtime state.
///
/// # Arguments
/// * `state` - the state
fn state_badge_class(state: &RuntimeState) -> &'static str {
    match state {
        RuntimeState::Usable => "text-bg-success",
        RuntimeState::Stopped => "text-bg-warning",
        RuntimeState::Unreachable => "text-bg-danger",
        RuntimeState::NotInstalled => "text-bg-secondary",
    }
}

/// Short word for a runtime state.
///
/// # Arguments
/// * `state` - the state
fn state_tag(state: &RuntimeState) -> &'static str {
    match state {
        RuntimeState::Usable => "in use",
        RuntimeState::Stopped => "stopped",
        RuntimeState::Unreachable => "not reachable",
        RuntimeState::NotInstalled => "not installed",
    }
}

/// Settings section that lets the user change the memory of the container VM with a slider
/// (podman machine, Docker Desktop, WSL2). Renders nothing without a [`RuntimeStatusHandle`] or
/// when the platform cannot change the memory. Nothing changes before the user presses the button.
#[component]
pub fn MemorySetting() -> Element {
    // Hooks first: the offer comes and goes with the status, the hooks must not
    let mut chosen = use_signal(|| None::<u64>);
    let Some(handle) = try_use_context::<RuntimeStatusHandle>() else {
        return rsx! {};
    };
    let Some(fix) = handle.status.read().memory_fix.clone() else {
        return rsx! {};
    };
    let value = chosen.read().unwrap_or_else(|| fix.initial_mebibytes());
    let summary = fix.summary(value);
    let busy = *handle.adjusting.read();
    let unchanged = fix.is_unchanged(value);
    let current = fix
        .current_mebibytes
        .map(|current| format!("{:.1} GB", current as f64 / 1024.0))
        .unwrap_or_else(|| "an unknown amount of memory".to_string());
    let label_class = if fix.is_heavy(value) {
        "text-warning-emphasis"
    } else {
        "text-body-secondary"
    };
    let low = fix
        .current_mebibytes
        .is_some_and(|current| fix.is_small(current));
    rsx! {
        h2 { class: "h4 mt-4", "Container engine memory" }
        p {
            "Workflows run in a container engine that has {current} of memory. Workflows with larger tasks are stopped when it runs out. "
            "{fix.impact}"
        }
        if low {
            p { class: "text-warning-emphasis", "That is little: raising it to 4 GB or more is recommended." }
        }
        input {
            r#type: "range",
            class: "form-range",
            min: "{fix.minimum_mebibytes}",
            max: "{fix.maximum_mebibytes}",
            step: "{fix.step_mebibytes}",
            value: "{value}",
            disabled: busy,
            aria_label: "Memory for workflows",
            oninput: move |event| {
                if let Ok(mebibytes) = event.value().parse::<u64>() {
                    chosen.set(Some(mebibytes));
                }
            },
        }
        p { class: "mb-1 {label_class}", "{summary}" }
        if fix.is_heavy(value) {
            p { class: "mb-1 text-warning-emphasis", "Your computer may become slow with this much." }
        }
        if fix.is_small(value) {
            p { class: "mb-1 text-body-secondary", "Large workflows may still fail with this little." }
        }
        if let Some(message) = handle.adjust_error.read().clone() {
            p { class: "mb-1 text-danger", "{message}" }
        }
        button {
            r#type: "button",
            class: "btn btn-warning",
            disabled: busy || unchanged,
            onclick: move |_| handle.adjust_memory.call(value),
            if busy {
                span { class: "spinner-border spinner-border-sm me-2", role: "status" }
                "Restarting the container engine..."
            } else {
                "Restart engine with {value as f64 / 1024.0:.1} GB"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hints from the worker availability: none worker, or only others
    #[test]
    fn worker_engine_hints() {
        let none = EnginesResponse {
            unavailable: vec![Engine::Nextflow, Engine::Snakemake],
            workers_online: 0,
        };
        assert_eq!(
            worker_engine_hint(&none, &Engine::Nextflow).as_deref(),
            Some("No worker online")
        );
        assert_eq!(worker_engine_hint(&none, &Engine::Cwl), None);
        let some = EnginesResponse {
            unavailable: vec![Engine::Snakemake],
            workers_online: 2,
        };
        assert_eq!(
            worker_engine_hint(&some, &Engine::Snakemake).as_deref(),
            Some("No online worker can run Snakemake workflows")
        );
        assert_eq!(worker_engine_hint(&some, &Engine::Nextflow), None);
    }
}

/// Which kind of host the UI talks to: the desktop app provides the [`RuntimeStatusHandle`]
/// (runs happen on the user's own computer), the web frontend does not (a server with workers).
pub fn execution_host() -> ExecutionHost {
    if try_consume_context::<RuntimeStatusHandle>().is_some() {
        ExecutionHost::Desktop
    } else {
        ExecutionHost::Server
    }
}

/// Info box saying what a workflow of `engine` has to expect from the execution environment
/// (executor and software deployment are fixed by MAcWorP), worded for the desktop app or a
/// server, see [`Engine::execution_environment`].
///
/// # Arguments
/// * `engine` - engine of the workflow
#[component]
pub fn ExecutionEnvironmentNote(engine: Engine) -> Element {
    let text = engine.execution_environment(execution_host());
    rsx! {
        div {
            class: "alert alert-info",
            role: "note",
            "{text}"
        }
    }
}
