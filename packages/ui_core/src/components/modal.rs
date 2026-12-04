//! The one dialog shell of the app (wireframe `05-dialogs`): a Bootstrap `.modal` that stays
//! mounted and is shown by a signal. Closing by Escape and by a click on the dimmed area, focus
//! moving in on open, kept inside while open (Tab cycles) and returned to the trigger on close
//! are done here once, so every dialog behaves the same.

use dioxus::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counter that gives every dialog on a page its own element id.
static NEXT_MODAL: AtomicUsize = AtomicUsize::new(0);

/// Size variants of a dialog (wireframe 05: sm confirm, md share, lg start).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModalSize {
    /// Confirmations
    Sm,
    /// Default width
    #[default]
    Md,
    /// Dialogs with lists or grids
    Lg,
}

impl ModalSize {
    /// Bootstrap classes of the `.modal-dialog` element for this size.
    ///
    /// # Arguments
    /// * `scrollable` - whether the body scrolls inside the dialog while header and footer stay
    pub fn dialog_class(self, scrollable: bool) -> String {
        let size = match self {
            Self::Sm => " modal-sm",
            Self::Md => "",
            Self::Lg => " modal-lg",
        };
        let scroll = if scrollable {
            " modal-dialog-scrollable"
        } else {
            ""
        };
        format!("modal-dialog{size}{scroll}")
    }
}

/// Selector of the elements a dialog may focus or cycle through with Tab.
const FOCUSABLE: &str = "a[href], button:not(:disabled), input:not(:disabled):not([type=hidden]), \
select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex=\"-1\"])";

/// JavaScript run when the dialog `id` opens: remembers the focused element to return to, installs
/// (once) the Tab cycling inside the dialog and moves the focus in, to the element marked
/// `data-autofocus`, else the first focusable element of the body, footer or header.
///
/// # Arguments
/// * `id` - element id of the dialog
fn open_script(id: &str) -> String {
    format!(
        r#"
const dialog = document.getElementById("{id}");
if (dialog) {{
  dialog.__returnTo = document.activeElement;
  if (!dialog.__trap) {{
    dialog.__trap = true;
    dialog.addEventListener("keydown", (event) => {{
      if (event.key !== "Tab") return;
      const items = [...dialog.querySelectorAll('{FOCUSABLE}')].filter((item) => item.offsetParent !== null);
      if (items.length === 0) {{ event.preventDefault(); return; }}
      const first = items[0];
      const last = items[items.length - 1];
      const at = document.activeElement;
      if (event.shiftKey && (at === first || at === dialog)) {{ event.preventDefault(); last.focus(); }}
      else if (!event.shiftKey && (at === last || at === dialog)) {{ event.preventDefault(); first.focus(); }}
    }});
  }}
  setTimeout(() => {{
    const target = dialog.querySelector("[data-autofocus]")
      || dialog.querySelector('.modal-body :is(input, textarea, select, button, a[href])')
      || dialog.querySelector('.modal-footer button, .modal-header button');
    (target || dialog).focus();
  }}, 50);
}}
"#
    )
}

/// JavaScript run when the dialog `id` closes: focuses the element that had the focus when it
/// opened, if it is still in the page.
///
/// # Arguments
/// * `id` - element id of the dialog
fn close_script(id: &str) -> String {
    format!(
        r#"
const dialog = document.getElementById("{id}");
const trigger = dialog && dialog.__returnTo;
if (trigger && document.contains(trigger)) trigger.focus();
"#
    )
}

/// Props of [`Modal`]
#[derive(Clone, PartialEq, Props)]
pub struct ModalProps {
    /// Whether the dialog is shown
    pub is_open: ReadSignal<bool>,
    /// Called when the user closes the dialog with Escape, the × button or a click on the dimmed area
    pub on_close: Callback<()>,
    /// Content of the header next to the × button
    pub title: Element,
    /// Width of the dialog
    #[props(default)]
    pub size: ModalSize,
    /// Lets the dialog grow to 95% of the window (up to 1800px), for grids such as sample sheets
    #[props(default)]
    pub wide: bool,
    /// Keeps header and footer in view and scrolls the body
    #[props(default)]
    pub scrollable: bool,
    /// Body of the dialog
    pub children: Element,
    /// Buttons of the footer, secondary left of primary (wireframe 05)
    pub footer: Element,
}

/// A dialog that closes on Escape and on a click on the dimmed area, takes the focus when it
/// opens (an element marked `data-autofocus`, else the first control of the body), keeps Tab inside
/// and gives the focus back to the trigger on close.
///
/// # Arguments
/// * `is_open` - whether the dialog is shown
/// * `on_close` - called when the user asks to close it
/// * `title` - header content
/// * `size` - width variant
/// * `wide` - allow up to 95% of the window width
/// * `scrollable` - scroll the body, keep header and footer in view
/// * `children` - body
/// * `footer` - footer buttons
#[component]
pub fn Modal(props: ModalProps) -> Element {
    let id = use_hook(|| format!("modal-{}", NEXT_MODAL.fetch_add(1, Ordering::Relaxed)));
    let mut was_open = use_signal(|| false);

    use_effect({
        let id = id.clone();
        move || {
            let open = *props.is_open.read();
            if open == *was_open.peek() {
                return;
            }
            was_open.set(open);
            let script = if open {
                open_script(&id)
            } else {
                close_script(&id)
            };
            let _ = document::eval(&script);
        }
    });

    let open = *props.is_open.read();
    let dialog_style = props.wide.then_some("max-width: min(95vw, 1800px);");
    rsx! {
        div {
            id: "{id}",
            class: if open { "modal show" } else { "modal" },
            style: if open { "display: block;" } else { "display: none;" },
            tabindex: "-1",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "{id}-title",
            // Escape closes from anywhere inside the dialog
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    props.on_close.call(());
                }
            },
            // A click on the dimmed area closes, a click inside the dialog stops below
            onclick: move |_| props.on_close.call(()),
            div {
                class: props.size.dialog_class(props.scrollable),
                style: dialog_style,
                onclick: move |event| event.stop_propagation(),
                div {
                    class: "modal-content",
                    div {
                        class: "modal-header",
                        h5 {
                            id: "{id}-title",
                            class: "modal-title",
                            {props.title}
                        }
                        button {
                            r#type: "button",
                            class: "btn-close",
                            aria_label: "Close",
                            onclick: move |_| props.on_close.call(()),
                        }
                    }
                    div {
                        class: "modal-body",
                        {props.children}
                    }
                    div {
                        class: "modal-footer",
                        {props.footer}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
/// Tests of the dialog helpers.
mod tests {
    use super::*;

    /// Size classes follow wireframe 05, `scrollable` adds Bootstrap's body scrolling.
    #[test]
    fn sizes_map_to_bootstrap_classes() {
        assert_eq!(ModalSize::Sm.dialog_class(false), "modal-dialog modal-sm");
        assert_eq!(ModalSize::Md.dialog_class(false), "modal-dialog");
        assert_eq!(
            ModalSize::Lg.dialog_class(true),
            "modal-dialog modal-lg modal-dialog-scrollable"
        );
    }

    /// Both scripts address the dialog by its id, and the open script marks where Tab cycles.
    #[test]
    fn scripts_name_the_dialog() {
        assert!(open_script("modal-7").contains(r#"getElementById("modal-7")"#));
        assert!(open_script("modal-7").contains("data-autofocus"));
        assert!(close_script("modal-7").contains(r#"getElementById("modal-7")"#));
    }
}
