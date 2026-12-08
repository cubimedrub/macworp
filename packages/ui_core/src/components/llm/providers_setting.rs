use std::collections::HashMap;

use dioxus::prelude::*;
use macworp_core::llm::{
    AddLocalProviderRequest, LocalProviderEntry, LocalProvidersResponse, ProviderKind,
};
use strum::IntoEnumIterator;

use crate::{
    components::{
        icon::{DoubleClickMark, Icon, IconName},
        use_feedback, BusySpinner, EmptyState, ErrorAlert,
    },
    configuration::Configuration,
    session::Session,
    storage::IsStorage,
};

/// What a provider answered to the connection test.
#[derive(Debug, Clone, PartialEq)]
struct TestResult {
    /// Whether it answered
    ok: bool,
    /// The start of the answer, or the reduced reason of the failure
    message: String,
}

/// A line under the list that says where the keys are, so the user knows what protects them.
///
/// # Arguments
/// * `keychain` - whether the operating system's keychain holds the keys
fn key_storage_note(keychain: bool) -> &'static str {
    if keychain {
        "API keys are kept in your computer's keychain and are never shown again."
    } else {
        "The keychain of this computer is not available, so API keys are kept in a file in the \
         app data folder that only your user can read. They are never shown again."
    }
}

/// What the form needs to know about a kind.
///
/// # Arguments
/// * `kind` - the provider kind
fn kind_hint(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAiCompatible => {
            "Any server that speaks the OpenAI API (llama.cpp, vLLM, LM Studio, ...). Enter its \
             address, for example http://localhost:8080/v1/. A key only if the server asks for one."
        }
        ProviderKind::Ollama => {
            "A local or remote Ollama server. The address is optional (default http://localhost:11434)."
        }
        _ => "A hosted service. It needs an API key from your account with the provider.",
    }
}

/// Settings section of the desktop app: the AI providers that explain failed runs. The user adds
/// hosted providers (Claude, ChatGPT/OpenAI, Gemini, ...) with an API key or their own servers
/// (Ollama, llama.cpp, ...) with an address, picks the one in use (none = the AI help is off),
/// tests a connection and removes a provider with a double click. Keys are write-only: they go to
/// the keychain through the app and are never shown again. Everything goes through the backend.
#[component]
pub fn LlmProvidersSetting<S: IsStorage + 'static>() -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let mut feedback = use_feedback();

    let mut list: Signal<Option<LocalProvidersResponse>> = use_signal(|| None);
    let mut load_error: Signal<Option<String>> = use_signal(|| None);
    let mut test_results: Signal<HashMap<String, TestResult>> = use_signal(HashMap::new);
    let mut testing: Signal<Option<String>> = use_signal(|| None);

    let mut name = use_signal(String::new);
    let mut kind = use_signal(|| ProviderKind::Anthropic);
    let mut model = use_signal(String::new);
    let mut base_url = use_signal(String::new);
    let mut api_key = use_signal(String::new);

    let _loader = use_resource(move || async move {
        let result = async {
            let session = Session::new(storage, config)?;
            session
                .client
                .llm()
                .local_providers(&session.jwt)
                .await
                .map_err(|e| e.to_string())
        }
        .await;
        match result {
            Ok(loaded) => {
                load_error.set(None);
                list.set(Some(loaded));
            }
            Err(reason) => load_error.set(Some(reason)),
        }
    });

    let effective_name = move || {
        let typed = name().trim().to_string();
        if typed.is_empty() {
            kind().label().to_string()
        } else {
            typed
        }
    };
    let needs_url = kind().requires_base_url();
    let takes_url = !kind().has_fixed_endpoint();
    let needs_key = kind().requires_api_key();
    let can_add = !feedback.is_busy()
        && !model().trim().is_empty()
        && (!needs_url || !base_url().trim().is_empty())
        && (!needs_key || !api_key().trim().is_empty());

    let add = move || {
        if !can_add {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                let request = AddLocalProviderRequest {
                    name: effective_name(),
                    kind: kind(),
                    model: model().trim().to_string(),
                    base_url: Some(base_url().trim().to_string()).filter(|url| !url.is_empty()),
                    api_key: Some(api_key().trim().to_string()).filter(|key| !key.is_empty()),
                };
                session
                    .client
                    .llm()
                    .add_local_provider(&session.jwt, &request)
                    .await
                    .map_err(|e| e.to_string())
            };
            if let Some(updated) = feedback.run("add the provider", work).await {
                // The key must not stay in the page
                api_key.set(String::new());
                name.set(String::new());
                model.set(String::new());
                base_url.set(String::new());
                list.set(Some(updated));
                feedback.succeeded("Provider added.");
            }
        });
    };

    let select = move |chosen: Option<String>| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .llm()
                    .select_local_provider(&session.jwt, chosen.as_deref())
                    .await
                    .map_err(|e| e.to_string())
            };
            if let Some(updated) = feedback.run("choose the provider", work).await {
                list.set(Some(updated));
            }
        });
    };

    let remove = move |removed: String| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .llm()
                    .remove_local_provider(&session.jwt, &removed)
                    .await
                    .map_err(|e| e.to_string())
            };
            if let Some(updated) = feedback.run("remove the provider", work).await {
                test_results.write().remove(&removed);
                list.set(Some(updated));
            }
        });
    };

    let test = move |tested: String| {
        if testing().is_some() {
            return;
        }
        spawn(async move {
            testing.set(Some(tested.clone()));
            test_results.write().remove(&tested);
            let result = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .llm()
                    .test_local_provider(&session.jwt, &tested)
                    .await
                    .map_err(|e| e.to_string())
            }
            .await;
            let result = match result {
                Ok(answer) => TestResult {
                    ok: answer.ok,
                    message: answer.message,
                },
                Err(reason) => TestResult {
                    ok: false,
                    message: reason,
                },
            };
            test_results.write().insert(tested, result);
            testing.set(None);
        });
    };

    let current = list();
    let any_selected = current
        .as_ref()
        .is_some_and(|loaded| loaded.providers.iter().any(|entry| entry.selected));

    rsx! {
        h2 { class: "h4 mt-4", "AI help for failed runs" }
        p { class: "text-body-secondary",
            "A failed run offers \"Explain this failure\". It sends the end of the run's log to the \
             provider you choose here; secrets, e-mail addresses and user names in paths are masked \
             first. Nothing is sent until you add a provider and choose it. Use your own server \
             (Ollama, llama.cpp) if the logs must not leave this computer."
        }
        if let Some(reason) = load_error() {
            ErrorAlert { action: "load the AI providers", error: reason }
        }
        {feedback.alerts()}
        if let Some(loaded) = current.clone() {
            ul { class: "list-group mb-2",
                li { class: "list-group-item",
                    div { class: "form-check mb-0",
                        input {
                            class: "form-check-input",
                            r#type: "radio",
                            name: "llm-selected",
                            id: "llm-selected-none",
                            checked: !any_selected,
                            disabled: feedback.is_busy(),
                            onchange: move |_| select(None),
                        }
                        label { class: "form-check-label", r#for: "llm-selected-none",
                            "Off (the AI help is not offered)"
                        }
                    }
                }
                for (index , entry) in loaded.providers.iter().cloned().enumerate() {
                    {
                        let result = test_results.read().get(&entry.name).cloned();
                        provider_row(index, entry, testing(), result, feedback.is_busy(), select, test, remove)
                    }
                }
            }
            if loaded.providers.is_empty() {
                EmptyState { text: "No provider yet. Add one below." }
            }
            small { class: "text-body-secondary d-block mb-3", "{key_storage_note(loaded.keychain)}" }
        }

        h3 { class: "h5 mt-3", "Add a provider" }
        form {
            id: "llm-provider-form",
            onsubmit: move |event| {
                event.prevent_default();
                add();
            },
            div { class: "row g-3 mb-3",
                div { class: "col-md-4",
                    label { class: "form-label", r#for: "llm-provider-kind", "Provider" }
                    select {
                        id: "llm-provider-kind",
                        class: "form-select",
                        value: "{kind()}",
                        onchange: move |event| {
                            if let Ok(chosen) = event.value().parse::<ProviderKind>() {
                                kind.set(chosen);
                            }
                        },
                        for option in ProviderKind::iter() {
                            option { value: "{option}", selected: option == kind(), "{option.label()}" }
                        }
                    }
                }
                div { class: "col-md-4",
                    label { class: "form-label", r#for: "llm-provider-name", "Name in the list" }
                    input {
                        id: "llm-provider-name",
                        class: "form-control",
                        r#type: "text",
                        autocomplete: "off",
                        placeholder: "{kind().label()}",
                        value: "{name()}",
                        oninput: move |event| name.set(event.value()),
                    }
                }
                div { class: "col-md-4",
                    label { class: "form-label", r#for: "llm-provider-model", "Model" }
                    input {
                        id: "llm-provider-model",
                        class: "form-control",
                        r#type: "text",
                        autocomplete: "off",
                        placeholder: "Model name as the provider writes it",
                        value: "{model()}",
                        oninput: move |event| model.set(event.value()),
                    }
                }
                if takes_url {
                    div { class: "col-md-6",
                        label { class: "form-label", r#for: "llm-provider-url",
                            if needs_url { "Server address" } else { "Server address (optional)" }
                        }
                        input {
                            id: "llm-provider-url",
                            class: "form-control",
                            r#type: "text",
                            autocomplete: "off",
                            placeholder: "http://localhost:8080/v1/",
                            value: "{base_url()}",
                            oninput: move |event| base_url.set(event.value()),
                        }
                    }
                }
                div { class: "col-md-6",
                    label { class: "form-label", r#for: "llm-provider-key",
                        if needs_key { "API key" } else { "API key (optional)" }
                    }
                    input {
                        id: "llm-provider-key",
                        class: "form-control",
                        r#type: "password",
                        autocomplete: "off",
                        value: "{api_key()}",
                        oninput: move |event| api_key.set(event.value()),
                    }
                }
            }
            p { class: "text-body-secondary", "{kind_hint(kind())}" }
            button {
                r#type: "submit",
                class: "btn btn-primary",
                title: "Add the provider to the list",
                disabled: !can_add,
                BusySpinner { busy: feedback.is_busy() }
                "+ Add provider"
            }
        }
    }
}

/// One row of the list: the choice, what the provider is, its connection test and its removal.
///
/// # Arguments
/// * `index` - position in the list, makes the element ids unique
/// * `entry` - the provider
/// * `testing` - name of the provider whose test runs now
/// * `result` - the last test result of this provider
/// * `busy` - whether a change is running
/// * `select` - chooses a provider (`None` = off)
/// * `test` - tests a provider
/// * `remove` - removes a provider
#[allow(clippy::too_many_arguments)]
fn provider_row(
    index: usize,
    entry: LocalProviderEntry,
    testing: Option<String>,
    result: Option<TestResult>,
    busy: bool,
    select: impl Fn(Option<String>) + Copy + 'static,
    test: impl Fn(String) + Copy + 'static,
    remove: impl Fn(String) + Copy + 'static,
) -> Element {
    let id = format!("llm-selected-{index}");
    let running = testing.as_deref() == Some(entry.name.as_str());
    let selected_name = entry.name.clone();
    let tested_name = entry.name.clone();
    let removed_name = entry.name.clone();
    let place = entry.base_url.clone().unwrap_or_default();
    rsx! {
        li { key: "{entry.name}", class: "list-group-item",
            div { class: "d-flex flex-wrap align-items-center gap-2",
                div { class: "form-check mb-0 flex-fill",
                    input {
                        class: "form-check-input",
                        r#type: "radio",
                        name: "llm-selected",
                        id: "{id}",
                        checked: entry.selected,
                        disabled: busy,
                        onchange: move |_| select(Some(selected_name.clone())),
                    }
                    label { class: "form-check-label", r#for: "{id}",
                        strong { "{entry.name}" }
                        span { class: "ms-2 text-body-secondary",
                            "{entry.kind.label()}, {entry.model}"
                            if !place.is_empty() {
                                ", {place}"
                            }
                            if entry.has_key {
                                if entry.key_hint.is_empty() {
                                    ", key stored"
                                } else {
                                    ", key ending in {entry.key_hint}"
                                }
                            } else if entry.kind.requires_api_key() {
                                ", key missing"
                            }
                        }
                    }
                }
                button {
                    r#type: "button",
                    class: "btn btn-sm btn-outline-primary",
                    title: "Send a one-word prompt to this provider to check the connection",
                    disabled: testing.is_some(),
                    onclick: move |_| test(tested_name.clone()),
                    BusySpinner { busy: running }
                    "Test connection"
                }
                button {
                    r#type: "button",
                    class: "btn btn-sm btn-outline-danger",
                    title: "Double-click to remove this provider and its key",
                    aria_label: "Remove provider {entry.name} (double-click)",
                    disabled: busy,
                    ondoubleclick: move |_| remove(removed_name.clone()),
                    Icon { name: IconName::Xmark }
                    DoubleClickMark {}
                }
            }
            if let Some(result) = result {
                div { class: "mt-2",
                    span {
                        class: if result.ok { "badge text-bg-success" } else { "badge text-bg-danger" },
                        role: if result.ok { "status" } else { "alert" },
                        "{result.message}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The note names the keychain, or the private file when there is none.
    #[test]
    fn key_storage_note_says_where_keys_are() {
        assert!(key_storage_note(true).contains("keychain"));
        assert!(key_storage_note(false).contains("file"));
        assert!(key_storage_note(false).contains("never shown"));
    }

    /// Every kind has a hint for the form, and the self-hosted ones say what the address is.
    #[test]
    fn every_kind_has_a_hint() {
        for kind in ProviderKind::iter() {
            assert!(!kind_hint(kind).is_empty());
        }
        assert!(kind_hint(ProviderKind::OpenAiCompatible).contains("address"));
        assert!(kind_hint(ProviderKind::Ollama).contains("11434"));
    }
}
