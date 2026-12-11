use dioxus::prelude::*;
use macworp_core::llm::{ActiveProvider, ExplainAudience, LlmStatusResponse};

use super::key_dialog::KeyDialog;
use crate::{
    components::{use_feedback, BusySpinner, MarkdownHtml},
    configuration::Configuration,
    session::Session,
    storage::IsStorage,
};

/// Properties of [`ExplainPanel`].
#[derive(Clone, PartialEq, Props)]
pub struct ExplainPanelProps {
    /// The failed run to explain
    pub run_id: i64,
}

/// What the user is told before anything is sent: where the log tail goes and what is masked.
///
/// # Arguments
/// * `status` - the current offer of the server; its provider must be active
fn destination_note(status: &LlmStatusResponse) -> Option<String> {
    let (summary, whose) = match status.active {
        ActiveProvider::None => return None,
        ActiveProvider::Global => (status.global.as_ref()?, "chosen by the administrator"),
        ActiveProvider::Own => {
            let own = status.own.as_ref()?;
            // A hosted vendor's name is the label already; a server's host is worth naming
            let place = if own.destination.is_empty() || own.destination == own.kind.label() {
                String::new()
            } else {
                format!(", {}", own.destination)
            };
            return Some(format!(
                "Sends the end of the log to {} (model {}, your own settings{place}). Secrets, \
                 e-mail addresses and user names in paths are masked first.",
                own.kind.label(),
                own.model
            ));
        }
    };
    Some(format!(
        "Sends the end of the log to {} (model {}, {}), {}. Secrets, e-mail addresses and user \
         names in paths are masked first.",
        summary.kind.label(),
        summary.model,
        whose,
        summary.destination
    ))
}

/// "Explain this failure" for a failed run: asks the server's LLM provider and shows the answer
/// as it arrives as plain text; when it is complete, the backend renders it as sanitized
/// Markdown, which replaces the plain text (the plain text stays if rendering fails). Shows nothing when the AI help is off on the server. Tells the
/// user where the log goes before they ask, and offers the key dialog where the administrator
/// allows own keys.
///
/// # Arguments
/// * `run_id` - the failed run to explain
#[component]
pub fn ExplainPanel<S: IsStorage + 'static>(props: ExplainPanelProps) -> Element {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let mut feedback = use_feedback();

    let mut status: Signal<Option<LlmStatusResponse>> = use_signal(|| None);
    let mut answer = use_signal(String::new);
    let mut rendered: Signal<Option<String>> = use_signal(|| None);
    let mut asked: Signal<Option<ExplainAudience>> = use_signal(|| None);
    let mut key_dialog_open = use_signal(|| false);

    // The offer is read once per run shown; a failure leaves the help hidden
    let _status_loader = use_resource(move || async move {
        let Ok(session) = Session::new(storage, config) else {
            return;
        };
        match session.client.llm().status(&session.jwt).await {
            Ok(current) => status.set(Some(current)),
            Err(error) => tracing::debug!("The AI help is not available: {error}"),
        }
    });

    let run_id = props.run_id;
    let explain = move |audience: ExplainAudience| {
        if feedback.is_busy() {
            return;
        }
        spawn(async move {
            answer.set(String::new());
            rendered.set(None);
            asked.set(Some(audience));
            let work = async {
                let session = Session::new(storage, config)?;
                session
                    .client
                    .llm()
                    .explain(&session.jwt, run_id, audience, |text| {
                        answer.set(text.to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                let text = answer.peek().clone();
                if text.trim().is_empty() {
                    return Ok(());
                }
                // The backend removes raw HTML and unsafe links; on failure the plain text stays
                match session
                    .client
                    .workflow_integrations()
                    .preview_description(&session.jwt, text)
                    .await
                {
                    Ok(html) => rendered.set(Some(html)),
                    Err(error) => tracing::debug!("The answer is shown as plain text: {error}"),
                }
                Ok::<(), String>(())
            };
            feedback.run("explain the failure", work).await;
        });
    };

    let Some(current) = status() else {
        return rsx! {};
    };
    let usable = current.active != ActiveProvider::None;
    let may_set_own = current.allow_user_llms;
    if !usable && !may_set_own {
        return rsx! {};
    }
    let note = destination_note(&current);
    let answer_text = answer();
    let key_button_label = if current.own.is_some() {
        "Change my LLM"
    } else {
        "Use my own LLM"
    };

    rsx! {
        div { class: "card-body border-top",
            div { class: "d-flex flex-wrap gap-2 align-items-center mb-2",
                if usable {
                    button {
                        r#type: "button",
                        class: "btn btn-sm btn-primary",
                        title: "Plain words: what happened, who can fix it and what to do next",
                        disabled: feedback.is_busy(),
                        onclick: move |_| explain(ExplainAudience::User),
                        BusySpinner { busy: feedback.is_busy() && asked() == Some(ExplainAudience::User) }
                        if asked() == Some(ExplainAudience::User) { "Explain for users again" } else { "Explain for users" }
                    }
                    button {
                        r#type: "button",
                        class: "btn btn-sm btn-outline-primary",
                        title: "Technical: the log lines that show the cause and what to check",
                        disabled: feedback.is_busy(),
                        onclick: move |_| explain(ExplainAudience::Expert),
                        BusySpinner { busy: feedback.is_busy() && asked() == Some(ExplainAudience::Expert) }
                        if asked() == Some(ExplainAudience::Expert) { "Explain for experts again" } else { "Explain for experts" }
                    }
                }
                if may_set_own {
                    button {
                        r#type: "button",
                        class: "btn btn-sm btn-outline-primary",
                        title: "Store your own API key, or the address of your own model server",
                        onclick: move |_| key_dialog_open.set(true),
                        "{key_button_label}"
                    }
                }
            }
            if let Some(note) = note {
                small { class: "text-muted d-block", "{note}" }
            } else {
                small { class: "text-muted d-block",
                    "The AI help is not set up. Add your own API key or your own model server to use it."
                }
            }
            {feedback.alerts()}
            if !answer_text.is_empty() {
                div { class: "border rounded p-2 mt-2",
                    if let Some(html) = rendered() {
                        MarkdownHtml { html }
                    } else {
                        // Plain text while it streams: never interpreted as markup
                        div { style: "white-space: pre-wrap", "{answer_text}" }
                    }
                    if !feedback.is_busy() {
                        small { class: "text-muted d-block mt-2",
                            "Written by an AI from the end of the log. It can be wrong."
                        }
                    }
                }
            }
            KeyDialog::<S> {
                is_open: key_dialog_open,
                status: current,
                on_close: move |_| key_dialog_open.set(false),
                on_changed: move |new_status| status.set(Some(new_status)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use macworp_core::llm::{OwnProviderSummary, ProviderKind, ProviderSummary};

    use super::*;

    /// A status with the given active provider, a global Ollama server and an own Anthropic key.
    ///
    /// # Arguments
    /// * `active` - which provider a request would use
    fn status(active: ActiveProvider) -> LlmStatusResponse {
        LlmStatusResponse {
            active,
            allow_user_llms: true,
            global: Some(ProviderSummary {
                kind: ProviderKind::Ollama,
                model: "llama3.2".to_string(),
                destination: "10.1.2.3".to_string(),
            }),
            own: Some(OwnProviderSummary {
                kind: ProviderKind::Anthropic,
                model: "claude".to_string(),
                base_url: String::new(),
                key_hint: "WXYZ".to_string(),
                destination: "Anthropic".to_string(),
            }),
        }
    }

    /// Nothing is announced while the help is off for the user.
    #[test]
    fn no_note_without_a_provider() {
        assert_eq!(destination_note(&status(ActiveProvider::None)), None);
    }

    /// The note names the provider, the model and, for the administrator's server, where it is.
    #[test]
    fn note_says_where_the_log_goes() {
        let global = destination_note(&status(ActiveProvider::Global)).unwrap();
        assert!(global.contains("llama3.2"), "{global}");
        assert!(global.contains("10.1.2.3"), "{global}");
        assert!(global.contains("administrator"), "{global}");
        assert!(global.contains("masked"), "{global}");
        let own = destination_note(&status(ActiveProvider::Own)).unwrap();
        assert!(
            own.contains("claude") && own.contains("your own settings"),
            "{own}"
        );
        assert!(!own.contains("10.1.2.3"), "{own}");
    }
}
