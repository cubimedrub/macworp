use std::path::PathBuf;

use dioxus::prelude::*;

use super::local_url::LocalFileUrls;
use crate::{client::Client, configuration::Configuration, storage::IsStorage};

/// Loads the bytes of a project file for a viewer, authenticated with the JWT (see
/// `ProjectsClient::read_bytes`). The resource holds `Ok(None)` if the file does not exist (any
/// more) and the error text if loading failed.
///
/// # Arguments
/// * `project_id` - The project the file belongs to
/// * `path` - The file, relative to the project
pub fn use_file_bytes<S: IsStorage + 'static>(
    project_id: i64,
    path: PathBuf,
) -> Resource<Result<Option<Vec<u8>>, String>> {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    use_resource(move || {
        let path = path.clone();
        async move {
            let jwt = storage
                .read()
                .jwt()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Not logged in".to_string())?;
            let config = config.read().clone();
            let client = Client::new(config.base_url().to_string(), config.timeout());
            client
                .projects()
                .read_bytes(&jwt, project_id, &path)
                .await
                .map_err(|error| error.to_string())
        }
    })
}

/// Address a viewer element (`<img>`, `<object>`) loads a project file from, so the browser
/// reads (and caches) the file itself and nothing large passes through the UI code. On the
/// desktop, which provides [`LocalFileUrls`], it is the address of the window's own protocol.
/// Elsewhere it is the inline URL of the backend with a fresh one-time token, which works once:
/// every element that loads the file calls this itself, and the hook runs once per mount.
///
/// # Arguments
/// * `project_id` - The project the file belongs to
/// * `path` - The file, relative to the project
pub fn use_inline_url<S: IsStorage + 'static>(
    project_id: i64,
    path: PathBuf,
) -> Resource<Result<String, String>> {
    let storage = use_context::<Signal<S>>();
    let config = use_context::<Signal<Configuration>>();
    let local_urls = try_use_context::<LocalFileUrls>();
    use_resource(move || {
        let path = path.clone();
        let local_urls = local_urls.clone();
        async move {
            if let Some(urls) = local_urls {
                return Ok(urls.url(project_id, &path));
            }
            let jwt = storage
                .read()
                .jwt()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Not logged in".to_string())?;
            let config = config.read().clone();
            let client = Client::new(config.base_url().to_string(), config.timeout());
            let token = client
                .users()
                .one_time_token(&jwt)
                .await
                .map_err(|error| error.to_string())?;
            client
                .projects()
                .inline_url(project_id, &path, &token)
                .map_err(|error| error.to_string())
        }
    })
}
