//! The window of the app on Linux: a header bar as the title bar and no menu bar.
//!
//! On Wayland GTK 3 draws a generic title bar for a window without a header bar, and on KDE Plasma
//! that one is taller than the title bars of the desktop's own apps. A `GtkHeaderBar` is what GTK
//! apps use, and desktop themes (Breeze-GTK on KDE, Adwaita on GNOME) style it to match. The
//! default menu bar of Dioxus (Window and Edit with items such as "Hide others") does nothing on
//! Linux and only leaves an empty row below the title bar.

use std::{cell::Cell, rc::Rc};

use dioxus::desktop::{
    tao::{
        platform::unix::WindowExtUnix,
        window::{Window, WindowBuilder},
    },
    Config,
};
use gtk::{gdk::EventType, prelude::*};

/// The left mouse button in GTK.
const LEFT_BUTTON: u32 = 1;

/// Distance in pixels the pointer has to travel with the button held before a press on the title
/// bar becomes a window move (GTK's default drag threshold).
const DRAG_THRESHOLD: f64 = 8.0;

/// Title of the window.
const WINDOW_TITLE: &str = "MAcWorP";

/// Settings of the Linux window.
pub struct LinuxWindow;

impl LinuxWindow {
    /// Adds the Linux window settings to a configuration: no menu bar, and a header bar installed
    /// as the title bar before the window is first shown.
    ///
    /// GTK accepts a title bar only on a window that is not realized yet, but tao shows a new
    /// window at once. So the window is created hidden, gets its header bar in the `on_window`
    /// hook of Dioxus (called right after the window is built, before the web view) and is shown
    /// afterwards.
    ///
    /// # Arguments
    ///
    /// * `configuration` - the window configuration to extend
    pub fn configure(configuration: Config) -> Config {
        configuration
            .with_window(
                WindowBuilder::new()
                    .with_title(WINDOW_TITLE)
                    .with_visible(false),
            )
            .with_menu(None)
            .with_on_window(|window, _| {
                Self::install_header_bar(&window);
                window.set_visible(true);
            })
    }

    /// Makes a header bar with the window's title and the window buttons the window's title bar,
    /// and lets it move the window.
    ///
    /// tao handles the button presses of the whole window and marks them as handled, and GTK's own
    /// gestures for the title bar do not see presses on its empty part (checked on KDE Plasma
    /// Wayland). The window's raw `event` signal does see every press before any other handler, so
    /// the title bar is handled there: a left press on the empty part (not on a button) followed by
    /// a movement past [`DRAG_THRESHOLD`] moves the window, a double click maximizes or restores
    /// it. Both go through the window manager, so they work on Wayland and X11. Everything else,
    /// including presses on the buttons, passes through.
    ///
    /// # Arguments
    ///
    /// * `window` - the window, not shown yet
    fn install_header_bar(window: &Window) {
        let gtk_window = window.gtk_window().clone();
        let header_bar = gtk::HeaderBar::new();
        header_bar.set_show_close_button(true);
        header_bar.set_title(Some(&window.title()));
        header_bar.show();
        gtk_window.set_titlebar(Some(&header_bar));

        // Where the left button was pressed on the empty title bar, until it moves or is released
        let pressed_at: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
        gtk_window.connect_event(move |window, event| {
            let Some((x, y)) = event.coords() else {
                return gtk::glib::Propagation::Proceed;
            };
            let left_button = event.button() == Some(LEFT_BUTTON);
            match event.event_type() {
                EventType::ButtonPress
                    if left_button && Self::is_on_empty_title_bar(window, &header_bar, x, y) =>
                {
                    pressed_at.set(Some((x, y)));
                    gtk::glib::Propagation::Stop
                }
                EventType::DoubleButtonPress
                    if left_button && Self::is_on_empty_title_bar(window, &header_bar, x, y) =>
                {
                    pressed_at.set(None);
                    if window.is_maximized() {
                        window.unmaximize();
                    } else {
                        window.maximize();
                    }
                    gtk::glib::Propagation::Stop
                }
                EventType::ButtonRelease if left_button && pressed_at.take().is_some() => {
                    gtk::glib::Propagation::Stop
                }
                EventType::MotionNotify => {
                    let Some((start_x, start_y)) = pressed_at.get() else {
                        return gtk::glib::Propagation::Proceed;
                    };
                    if (x - start_x).hypot(y - start_y) >= DRAG_THRESHOLD {
                        pressed_at.set(None);
                        let (root_x, root_y) = event.root_coords().unwrap_or((x, y));
                        window.begin_move_drag(
                            LEFT_BUTTON as i32,
                            root_x as i32,
                            root_y as i32,
                            event.time(),
                        );
                    }
                    gtk::glib::Propagation::Stop
                }
                _ => gtk::glib::Propagation::Proceed,
            }
        });
    }

    /// Tells whether a point of the window is on the header bar but not on one of its buttons.
    ///
    /// # Arguments
    ///
    /// * `window` - the window the point is relative to
    /// * `header_bar` - the title bar of the window
    /// * `x` - horizontal position in the window, in pixels
    /// * `y` - vertical position in the window, in pixels
    fn is_on_empty_title_bar(
        window: &gtk::ApplicationWindow,
        header_bar: &gtk::HeaderBar,
        x: f64,
        y: f64,
    ) -> bool {
        Self::contains(window, header_bar.upcast_ref(), x, y)
            && !Self::button_at(window, header_bar.upcast_ref(), x, y)
    }

    /// Tells whether a point of the window is inside a widget.
    ///
    /// # Arguments
    ///
    /// * `window` - the window the point is relative to
    /// * `widget` - the widget to test
    /// * `x` - horizontal position in the window, in pixels
    /// * `y` - vertical position in the window, in pixels
    fn contains(window: &gtk::ApplicationWindow, widget: &gtk::Widget, x: f64, y: f64) -> bool {
        let Some((left, top)) = widget.translate_coordinates(window, 0, 0) else {
            return false;
        };
        x >= f64::from(left)
            && y >= f64::from(top)
            && x < f64::from(left + widget.allocated_width())
            && y < f64::from(top + widget.allocated_height())
    }

    /// Tells whether a button inside a widget (at any depth, internal children included) is at a
    /// point of the window.
    ///
    /// # Arguments
    ///
    /// * `window` - the window the point is relative to
    /// * `widget` - the widget whose children are searched
    /// * `x` - horizontal position in the window, in pixels
    /// * `y` - vertical position in the window, in pixels
    fn button_at(window: &gtk::ApplicationWindow, widget: &gtk::Widget, x: f64, y: f64) -> bool {
        let Some(container) = widget.downcast_ref::<gtk::Container>() else {
            return false;
        };
        // `forall` also visits internal children: the header bar's window buttons are internal,
        // `children()` would skip them
        let mut found = false;
        container.forall(|child| {
            found = found
                || (child.is::<gtk::Button>() && Self::contains(window, child, x, y))
                || Self::button_at(window, child, x, y);
        });
        found
    }
}
