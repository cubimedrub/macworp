use crate::components::icon::{Icon, IconName};
use crate::documentation::documentation_url;
use dioxus::prelude::*;

use crate::{
    client::Client,
    components::{
        llm::OwnLlmButton, AccountDeletionRules, BrandLogo, BrandLogoVariant, ConfirmationDialog,
        ShowAllToggle,
    },
    configuration::Configuration,
    current_user::CurrentUser,
    logout::{return_to_login, LogoutEnabled},
    router::IsRouter,
    runtime_status::{EngineAvailability, RuntimeStatusBar},
    session::Session,
    sharing::SharingEnabled,
    storage::IsStorage,
    theme::ThemeToggle,
};

/// Whether the sidebar shows labels (wide screens) or only icons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NavigationState {
    /// Icons and labels
    Open,
    /// Icons only
    Close,
}

#[component]
pub fn TwoPane<R: IsRouter, S: IsStorage + 'static>() -> Element {
    let config = use_context::<Signal<Configuration>>();
    let storage = use_context::<Signal<S>>();

    // Check if user is logged in
    match storage.read().jwt() {
        Ok(Some(_)) => {}
        Ok(None) => {
            let nav = navigator();
            nav.push(R::login_route(Some(
                "Please log in to access the application".to_string(),
            )));
        }
        Err(err) => {
            let nav = navigator();
            nav.push(R::error_route(format!("{err}")));
        }
    }

    let frontend_version = use_signal(|| env!("CARGO_PKG_VERSION"));
    let mut navigation_state = use_signal(|| NavigationState::Open);

    let backend_version: Resource<Option<String>> = use_resource(move || async move {
        let config = config.read().clone();
        Some(
            Client::new(config.base_url().to_string(), config.timeout())
                .utilities()
                .version()
                .await
                .unwrap_or("".to_string()),
        )
    });

    // Reading the route restarts the resource on every navigation, so a token that was revoked
    // or expired meanwhile sends the user to the login page instead of failing page by page.
    let route = use_route::<R>().to_string();
    let current_user_resource = use_resource(use_reactive!(|route| async move {
        let _ = route;
        let session = Session::new(storage, config).ok()?;
        match session.client.users().current(&session.jwt).await {
            Ok(user) => Some(user),
            Err(err) if err.is_unauthorized() => {
                return_to_login::<R, S>(
                    storage,
                    "Your session is no longer valid, please log in again",
                );
                None
            }
            Err(_) => None,
        }
    }));
    let current_user = use_context_provider(|| CurrentUser::new(current_user_resource));

    // Engines the workers behind the backend can run, refreshed with every navigation. Only read
    // where the platform has no local runtime status (web).
    let mut engine_response = use_signal(|| None);
    use_context_provider(|| EngineAvailability {
        response: engine_response,
    });
    let route_for_engines = use_route::<R>().to_string();
    use_resource(use_reactive!(|route_for_engines| async move {
        let _ = route_for_engines;
        let Ok(session) = Session::new(storage, config) else {
            return;
        };
        match session.client.utilities().engines(&session.jwt).await {
            Ok(response) => engine_response.set(Some(response)),
            Err(err) => tracing::debug!("Cannot fetch engine availability: {err}"),
        }
    }));

    // Whether the backend offers the workflow hub; asked once, the setting only changes with a
    // restart of the backend. A failing request leaves the entry out.
    let features = use_resource(move || async move {
        let session = Session::new(storage, config).ok()?;
        session.client.utilities().features(&session.jwt).await.ok()
    });
    let hub_enabled = features.read().as_ref().is_some_and(|features| {
        features
            .as_ref()
            .is_some_and(|features| features.hub_enabled)
    });

    let sharing_enabled = SharingEnabled::from_context().is_enabled();
    let logout_enabled = LogoutEnabled::from_context().is_enabled();

    let mut is_delete_account_open = use_signal(|| false);
    let mut delete_account_error: Signal<Option<String>> = use_signal(|| None);

    // Deletes the own account, then behaves like a logout: the server rejects the token from now
    // on, so it is dropped and the user returns to the login page.
    // Logs out everywhere on the server, then forgets the token. A failing request means the
    // token was already invalid, so the local logout happens regardless.
    let logout = move |_| {
        spawn(async move {
            if let Ok(session) = Session::new(storage, config) {
                if let Err(err) = session.client.login().logout(&session.jwt).await {
                    tracing::warn!("Server-side logout failed: {err}");
                }
            }
            return_to_login::<R, S>(storage, "You were logged out");
        });
    };

    let delete_account = move |_| {
        let Some(user) = current_user.user() else {
            return;
        };
        spawn(async move {
            let result = match Session::new(storage, config) {
                Ok(session) => session
                    .client
                    .users()
                    .delete(&session.jwt, user.id)
                    .await
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            match result {
                Ok(()) => {
                    is_delete_account_open.set(false);
                    delete_account_error.set(None);
                    let mut storage = storage;
                    let stored = storage.write().set_jwt(None);
                    let nav = navigator();
                    match stored {
                        Ok(()) => {
                            nav.push(R::login_route(Some("Your account was deleted".to_string())))
                        }
                        Err(err) => nav.push(R::error_route(format!("{err}"))),
                    };
                }
                Err(e) => delete_account_error.set(Some(e)),
            }
        });
    };

    let toggle_navigation = move |_| {
        let new_state = match *navigation_state.read() {
            NavigationState::Open => NavigationState::Close,
            NavigationState::Close => NavigationState::Open,
        };
        navigation_state.set(new_state);
    };

    // Small screens: the sidebar is a drawer opened by the burger button. Any navigation closes it.
    let mut drawer_open = use_signal(|| false);
    let route_for_drawer = use_route::<R>().to_string();
    use_effect(use_reactive!(|route_for_drawer| {
        let _ = route_for_drawer;
        drawer_open.set(false);
    }));
    let collapsed = *navigation_state.read() == NavigationState::Close;

    // (target, icon, label) of the entries every user sees, then the optional ones.
    let mut entries: Vec<(NavigationTarget<R>, IconName, &'static str)> = vec![
        (R::project_index_route(), IconName::FolderOpen, "Projects"),
        (R::reference_route(), IconName::Dna, "Reference data"),
        (
            R::workflow_integration_index_route(),
            IconName::Diagram,
            "Workflow integration",
        ),
    ];
    if hub_enabled {
        entries.push((R::hub_route(), IconName::Store, "Workflow hub"));
    }
    if let Some(settings_route) = R::settings_route() {
        entries.push((settings_route, IconName::Gear, "Settings"));
    }
    if sharing_enabled {
        entries.push((R::group_index_route(), IconName::Users, "Groups"));
        if current_user.is_admin() {
            entries.push((R::user_index_route(), IconName::UserGear, "Users"));
        }
    }

    rsx!(
        div {
            class: "shell",
            onkeydown: move |event| {
                if event.key() == Key::Escape && drawer_open() {
                    drawer_open.set(false);
                }
            },

            ConfirmationDialog {
                is_open: is_delete_account_open,
                title: "Delete my account".to_string(),
                confirmation_button_label: "Delete my account".to_string(),
                confirmation_callback: Callback::new(delete_account),
                cancel_callback: Callback::new(move |_| is_delete_account_open.set(false)),
                AccountDeletionRules {}
                if let Some(message) = delete_account_error() {
                    div { class: "alert alert-danger", role: "alert", "{message}" }
                }
            }

            // Burger bar, only visible below the `md` breakpoint (see `.shell-topbar`). Both bars
            // are rub-blue in either theme, hence their own `data-bs-theme`.
            header {
                class: "shell-topbar",
                "data-bs-theme": "dark",
                button {
                    r#type: "button",
                    class: "btn btn-sm btn-outline-secondary",
                    aria_label: "Open menu",
                    aria_expanded: drawer_open().to_string(),
                    aria_controls: "sidebar",
                    onclick: move |_| drawer_open.set(!drawer_open()),
                    Icon { name: IconName::Menu }
                }
                BrandLogo { variant: BrandLogoVariant::Lockup, height: 28 }
            }

            if drawer_open() {
                div {
                    class: "shell-backdrop",
                    onclick: move |_| drawer_open.set(false),
                }
            }

            nav {
                id: "sidebar",
                aria_label: "Main navigation",
                class: if collapsed { "shell-sidebar shell-sidebar-collapsed" } else { "shell-sidebar" },
                "data-bs-theme": "dark",
                "data-open": drawer_open().to_string(),

                div {
                    class: "d-flex align-items-center justify-content-between gap-2 p-3",
                    if collapsed {
                        BrandLogo { variant: BrandLogoVariant::Mark, height: 28 }
                    } else {
                        BrandLogo { variant: BrandLogoVariant::Lockup, height: 36 }
                    }
                    button {
                        id: "collapse-btn",
                        r#type: "button",
                        class: "btn btn-sm btn-outline-secondary d-none d-md-inline-flex",
                        title: if collapsed { "Expand sidebar" } else { "Collapse sidebar" },
                        aria_label: if collapsed { "Expand sidebar" } else { "Collapse sidebar" },
                        onclick: toggle_navigation,
                        Icon { name: if collapsed { IconName::ChevronsRight } else { IconName::ChevronsLeft } }
                    }
                }

                ul {
                    class: "nav nav-pills flex-column flex-grow-1 px-2",
                    for (target, icon, label) in entries {
                        li {
                            key: "{label}",
                            class: "nav-item",
                            Link {
                                class: "nav-link d-flex align-items-center gap-2",
                                active_class: "active",
                                to: target,
                                title: label,
                                Icon { name: icon }
                                if !collapsed {
                                    "{label}"
                                }
                            }
                        }
                    }
                }

                div {
                    class: "d-flex flex-column gap-2 border-top p-3 small",

                    // Platforms without login (desktop) have one fixed user, so nothing to show.
                    if let Some(user) = current_user.user().filter(|_| logout_enabled && !collapsed) {
                        div {
                            class: "d-flex flex-column gap-1",
                            span {
                                class: "fw-bold",
                                Icon { name: IconName::User, class: "me-2" }
                                "{user.firstname} {user.lastname}"
                            }
                            span {
                                class: "text-muted",
                                "{user.username}"
                                if user.is_admin {
                                    span { class: "badge text-bg-secondary ms-2", "admin" }
                                }
                            }
                            button {
                                class: "btn btn-sm btn-outline-secondary mt-1",
                                onclick: logout,
                                Icon { name: IconName::Logout, class: "me-2" }
                                "Log out"
                            }
                            OwnLlmButton::<S> {}
                            if sharing_enabled {
                                button {
                                    class: "btn btn-sm btn-outline-danger",
                                    onclick: move |_| is_delete_account_open.set(true),
                                    Icon { name: IconName::UserSlash, class: "me-2" }
                                    "Delete my account"
                                }
                            }
                        }
                    }

                    a {
                        class: "btn btn-sm btn-outline-secondary",
                        href: documentation_url(),
                        target: "_blank",
                        rel: "noopener noreferrer",
                        title: "Open the documentation in the browser",
                        Icon { name: IconName::OpenExternal, class: if collapsed { "" } else { "me-2" } }
                        if !collapsed {
                            "Documentation"
                        }
                    }

                    if !collapsed {
                        ThemeToggle::<S> {}
                        ShowAllToggle::<S> {}
                        div {
                            class: "d-flex flex-column text-muted",
                            span { "Frontend version: {frontend_version}" }
                            span {
                                match &*backend_version.read() {
                                    Some(Some(version)) => rsx!("Backend version: {version}"),
                                    _ => rsx!("Backend version: unknown"),
                                }
                            }
                        }
                    }
                }
            }

            div {
                class: "d-flex flex-column flex-grow-1 shell-column",
                main {
                    class: "shell-main",
                    Outlet::<R> {}
                }
                RuntimeStatusBar {}
            }
        }
    )
}
