use dioxus::prelude::*;
use dioxus_free_icons::icons::ld_icons::{
    LdArrowDown, LdArrowLeft, LdArrowLeftRight, LdArrowUp, LdBan, LdCheck, LdChevronDown,
    LdChevronRight, LdChevronsLeft, LdChevronsRight, LdCircleCheck, LdCopy, LdCornerLeftUp, LdDna,
    LdDownload, LdExternalLink, LdEye, LdEyeOff, LdFile, LdFileInput, LdFolder, LdFolderOpen,
    LdFolderPlus, LdGripVertical, LdLoaderCircle, LdLockOpen, LdLogOut, LdMaximize, LdMenu, LdMoon,
    LdMousePointerClick, LdPlay, LdPlus, LdRefreshCw, LdRotateCw, LdSave, LdSettings, LdShare2,
    LdStore, LdSun, LdTable, LdTrash2, LdTriangleAlert, LdUser, LdUserCog, LdUserX, LdUsers,
    LdWorkflow, LdX, LdZoomIn, LdZoomOut,
};
use dioxus_free_icons::Icon as SvgIcon;

/// Every icon the UI uses, by meaning. The only place that knows which icon set draws them (today
/// Lucide through `dioxus-free-icons`), so changing the set means changing the match in [`Icon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    /// Arrow pointing down (move down)
    ArrowDown,
    /// Arrow pointing left (back)
    ArrowLeft,
    /// Arrow pointing up (move up)
    ArrowUp,
    /// Prohibition sign (disable)
    Ban,
    /// Check mark
    Check,
    /// Chevron pointing down (expanded)
    ChevronDown,
    /// Chevron pointing right (collapsed)
    ChevronRight,
    /// Double chevron pointing left (collapse sidebar)
    ChevronsLeft,
    /// Double chevron pointing right (expand sidebar)
    ChevronsRight,
    /// Check mark in a circle (validate)
    CircleCheck,
    /// Two overlapping pages (duplicate)
    Clone,
    /// Arrow that turns up and left (parent folder)
    CornerUp,
    /// DNA helix (reference data)
    Dna,
    /// Workflow diagram (workflow integrations)
    Diagram,
    /// Arrow down onto a line (download)
    Download,
    /// An eye (show)
    Eye,
    /// A crossed-out eye (hide)
    EyeOff,
    /// A file
    File,
    /// A file with an arrow into it (import)
    FileImport,
    /// A folder
    Folder,
    /// An open folder
    FolderOpen,
    /// A folder with a plus
    FolderPlus,
    /// Cog (settings)
    Gear,
    /// Six dots (drag handle)
    Grip,
    /// Open padlock (unlock)
    LockOpen,
    /// Arrow out of a door (log out)
    Logout,
    /// Burger menu
    Menu,
    /// Mouse pointer clicking: the action needs a double click (inline deletes and removes)
    DoubleClick,
    /// Crescent moon (dark theme)
    Moon,
    /// Plus sign (add)
    Plus,
    /// Magnifier with a plus (zoom in)
    ZoomIn,
    /// Magnifier with a minus (zoom out)
    ZoomOut,
    /// Arrow turning clockwise (rotate)
    RotateRight,
    /// Arrow leaving a box (open in a new tab or application)
    OpenExternal,
    /// Corners pointing outwards (fit to window)
    Maximize,
    /// Play triangle (start)
    Play,
    /// Two arrows in a circle (reload)
    Refresh,
    /// Floppy disk (save)
    Save,
    /// Nodes connected by lines (share)
    Share,
    /// Spinner arc (animate with `icon-spin`)
    Spinner,
    /// Shop front (the workflow hub)
    Store,
    /// Sun (light theme)
    Sun,
    /// Grid of cells (table)
    Table,
    /// Trash can (delete)
    Trash,
    /// Two arrows in opposite directions (switch)
    Swap,
    /// Warning triangle
    Warning,
    /// Single person
    User,
    /// Person with a cog (user administration)
    UserGear,
    /// Person crossed out (delete account)
    UserSlash,
    /// Several persons (groups)
    Users,
    /// A cross (close, remove)
    Xmark,
}

/// Properties of [`Icon`].
#[derive(Props, Clone, PartialEq)]
pub struct IconProps {
    /// Which icon to draw
    pub name: IconName,
    /// Extra classes of the `<svg>`, e.g. Bootstrap spacing (`me-1`) or `icon-spin`
    #[props(default)]
    pub class: String,
}

/// A monochrome icon: it takes the text colour and the font size of its surroundings (`1em`), so it
/// sits in buttons and menus like text. Decorative, hidden from screen readers; icon-only buttons
/// need an `aria_label`.
#[component]
pub fn Icon(props: IconProps) -> Element {
    let class = format!("icon {}", props.class);
    macro_rules! draw {
        ($shape:expr) => {
            rsx! {
                SvgIcon {
                    icon: $shape,
                    width: None,
                    height: None,
                    class: class,
                }
            }
        };
    }
    match props.name {
        IconName::ArrowDown => draw!(LdArrowDown),
        IconName::ArrowLeft => draw!(LdArrowLeft),
        IconName::ArrowUp => draw!(LdArrowUp),
        IconName::Ban => draw!(LdBan),
        IconName::Check => draw!(LdCheck),
        IconName::ChevronDown => draw!(LdChevronDown),
        IconName::ChevronRight => draw!(LdChevronRight),
        IconName::ChevronsLeft => draw!(LdChevronsLeft),
        IconName::ChevronsRight => draw!(LdChevronsRight),
        IconName::CircleCheck => draw!(LdCircleCheck),
        IconName::Clone => draw!(LdCopy),
        IconName::CornerUp => draw!(LdCornerLeftUp),
        IconName::Dna => draw!(LdDna),
        IconName::Diagram => draw!(LdWorkflow),
        IconName::Download => draw!(LdDownload),
        IconName::Eye => draw!(LdEye),
        IconName::EyeOff => draw!(LdEyeOff),
        IconName::File => draw!(LdFile),
        IconName::FileImport => draw!(LdFileInput),
        IconName::Folder => draw!(LdFolder),
        IconName::FolderOpen => draw!(LdFolderOpen),
        IconName::FolderPlus => draw!(LdFolderPlus),
        IconName::Gear => draw!(LdSettings),
        IconName::Grip => draw!(LdGripVertical),
        IconName::LockOpen => draw!(LdLockOpen),
        IconName::Logout => draw!(LdLogOut),
        IconName::Menu => draw!(LdMenu),
        IconName::DoubleClick => draw!(LdMousePointerClick),
        IconName::Moon => draw!(LdMoon),
        IconName::Plus => draw!(LdPlus),
        IconName::ZoomIn => draw!(LdZoomIn),
        IconName::ZoomOut => draw!(LdZoomOut),
        IconName::RotateRight => draw!(LdRotateCw),
        IconName::Maximize => draw!(LdMaximize),
        IconName::OpenExternal => draw!(LdExternalLink),
        IconName::Play => draw!(LdPlay),
        IconName::Refresh => draw!(LdRefreshCw),
        IconName::Save => draw!(LdSave),
        IconName::Share => draw!(LdShare2),
        IconName::Spinner => draw!(LdLoaderCircle),
        IconName::Store => draw!(LdStore),
        IconName::Sun => draw!(LdSun),
        IconName::Table => draw!(LdTable),
        IconName::Trash => draw!(LdTrash2),
        IconName::Swap => draw!(LdArrowLeftRight),
        IconName::Warning => draw!(LdTriangleAlert),
        IconName::User => draw!(LdUser),
        IconName::UserGear => draw!(LdUserCog),
        IconName::UserSlash => draw!(LdUserX),
        IconName::Users => draw!(LdUsers),
        IconName::Xmark => draw!(LdX),
    }
}

/// Marks a button that acts on a double click: the pointer-click icon with a small "x2". Put it
/// after the button's own icon and label; the button names the double click in its `aria_label`
/// and `title`, so the mark is hidden from screen readers.
#[component]
pub fn DoubleClickMark() -> Element {
    rsx! {
        span {
            class: "ms-1 d-inline-flex align-items-center",
            aria_hidden: "true",
            Icon { name: IconName::DoubleClick }
            small { class: "ms-1", "x2" }
        }
    }
}
