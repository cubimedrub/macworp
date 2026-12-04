//! Feedback for actions the user starts: one wording for failures ("Failed to <action>: <reason>"),
//! one place for the alert, a "pending" state so a button cannot be pressed twice, and a short
//! success note. Pages with several actions share one [`Feedback`], pages with one
//! `use_action` use [`ErrorAlert`] and [`BusySpinner`] directly.

use std::future::Future;

use dioxus::prelude::*;

/// The text of a failed action: "Failed to <action>: <reason>". A reason that already starts with
/// "Failed to" (an error type that names the action itself) is shown as it is, so the prefix does
/// not appear twice.
///
/// # Arguments
/// * `action` - what the user tried, as a verb phrase ("save the group", "create a project")
/// * `reason` - the error text
pub fn failure_message(action: &str, reason: &str) -> String {
    if reason.starts_with("Failed to") {
        reason.to_string()
    } else {
        format!("Failed to {action}: {reason}")
    }
}

/// Props of [`ErrorAlert`]
#[derive(Clone, PartialEq, Props)]
pub struct ErrorAlertProps {
    /// What the user tried, as a verb phrase ("delete the project")
    pub action: String,
    /// The error text
    pub error: String,
}

/// The red alert of a failed action, announced to screen readers, text per [`failure_message`].
///
/// # Arguments
/// * `action` - what the user tried, as a verb phrase
/// * `error` - the error text
#[component]
pub fn ErrorAlert(props: ErrorAlertProps) -> Element {
    rsx! {
        div {
            class: "alert alert-danger",
            role: "alert",
            "{failure_message(&props.action, &props.error)}"
        }
    }
}

/// Props of [`SuccessAlert`]
#[derive(Clone, PartialEq, Props)]
pub struct SuccessAlertProps {
    /// The confirmation, for example "Saved."
    pub text: String,
}

/// The green note after an action went through, announced politely to screen readers.
///
/// # Arguments
/// * `text` - the confirmation
#[component]
pub fn SuccessAlert(props: SuccessAlertProps) -> Element {
    rsx! {
        div { class: "alert alert-success", role: "status", "{props.text}" }
    }
}

/// Props of [`BusySpinner`]
#[derive(Clone, PartialEq, Props)]
pub struct BusySpinnerProps {
    /// Whether the action is running
    pub busy: bool,
}

/// A small spinner at the start of a button label while its action runs, nothing otherwise. The
/// button itself is `disabled` while busy so it cannot be pressed twice.
///
/// # Arguments
/// * `busy` - whether the action is running
#[component]
pub fn BusySpinner(props: BusySpinnerProps) -> Element {
    if !props.busy {
        return rsx! {};
    }
    rsx! {
        span {
            class: "spinner-border spinner-border-sm me-1",
            role: "status",
            aria_hidden: "true",
        }
    }
}

/// State of the actions of one page: whether one runs, the last failure and the last success.
/// Create it with [`use_feedback`], run every action through [`Feedback::run`] and show
/// [`Feedback::alerts`] under the page header.
#[derive(Clone, Copy)]
pub struct Feedback {
    /// Whether an action is running
    busy: Signal<bool>,
    /// Text of the last failure
    error: Signal<Option<String>>,
    /// Text of the last success
    notice: Signal<Option<String>>,
}

/// Creates the [`Feedback`] of a page (a hook: call it unconditionally at the top).
pub fn use_feedback() -> Feedback {
    Feedback {
        busy: use_signal(|| false),
        error: use_signal(|| None),
        notice: use_signal(|| None),
    }
}

impl Feedback {
    /// Whether an action is running; buttons use it for `disabled` and [`BusySpinner`].
    pub fn is_busy(&self) -> bool {
        (self.busy)()
    }

    /// Runs one action: marks the page busy, clears the earlier messages, and on failure shows
    /// "Failed to <action>: <reason>". Returns the value on success.
    ///
    /// # Arguments
    /// * `action` - what the user tries, as a verb phrase ("save the user")
    /// * `work` - the request; its error is the reason shown
    pub async fn run<T>(
        &mut self,
        action: &str,
        work: impl Future<Output = Result<T, String>>,
    ) -> Option<T> {
        self.busy.set(true);
        self.error.set(None);
        self.notice.set(None);
        let result = work.await;
        self.busy.set(false);
        match result {
            Ok(value) => Some(value),
            Err(reason) => {
                self.error.set(Some(failure_message(action, &reason)));
                None
            }
        }
    }

    /// Removes the failure and success messages, for example when a dialog opens again.
    pub fn clear(&mut self) {
        self.error.set(None);
        self.notice.set(None);
    }

    /// Shows a confirmation such as "Saved.".
    ///
    /// # Arguments
    /// * `text` - the confirmation
    pub fn succeeded(&mut self, text: &str) {
        self.notice.set(Some(text.to_string()));
    }

    /// Shows a failure that did not come from [`Feedback::run`].
    ///
    /// # Arguments
    /// * `action` - what the user tried, as a verb phrase
    /// * `reason` - the error text
    pub fn failed(&mut self, action: &str, reason: &str) {
        self.error.set(Some(failure_message(action, reason)));
    }

    /// The failure and success messages, nothing while there are none.
    pub fn alerts(&self) -> Element {
        rsx! {
            if let Some(message) = (self.error)() {
                div { class: "alert alert-danger", role: "alert", "{message}" }
            }
            if let Some(message) = (self.notice)() {
                SuccessAlert { text: message }
            }
        }
    }
}

#[cfg(test)]
/// Tests of the failure wording.
mod tests {
    use super::*;

    /// The action and the reason are joined, a reason that says "Failed to" already is kept.
    #[test]
    fn failure_message_prefixes_once() {
        assert_eq!(
            failure_message("save the group", "403 Forbidden"),
            "Failed to save the group: 403 Forbidden"
        );
        assert_eq!(
            failure_message("save the group", "Failed to fetch projects: timeout"),
            "Failed to fetch projects: timeout"
        );
    }
}
