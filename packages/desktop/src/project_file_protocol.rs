//! The window's own protocol for project files.
//!
//! The desktop webview cannot load project files by address: it refuses `file://` for a page that
//! is not itself a file, it hands every `http(s)` frame navigation to the system browser, and a
//! one-time token fails when a viewer requests its URL twice. So elements that load a URL
//! (`<img>`, `<object>`) get an address of this protocol, and the app answers it by asking the
//! embedded backend for the file with the user's JWT. The backend does the work: role check,
//! confinement to the project folder, symlink refusal, media type and security headers; the
//! app only hands the answer to the page.

use std::{borrow::Cow, path::PathBuf};

use dioxus::desktop::{
    wry::{
        http::{header, Request, Response, StatusCode},
        RequestAsyncResponder,
    },
    Config,
};
use macworp_ui_core::client::Client;

/// Answers the `macworp-file` protocol of the window.
#[derive(Clone)]
pub struct ProjectFileProtocol {
    /// Base URL of the embedded backend
    base_url: String,
    /// Request timeout of the backend client in seconds
    timeout: u64,
    /// JWT of the desktop user, sent to the backend with every request
    jwt: String,
    /// Runtime the requests run on: the handler of the window is called from the UI thread,
    /// where nothing drives tokio futures
    runtime: tokio::runtime::Handle,
}

impl ProjectFileProtocol {
    /// Name of the protocol.
    const SCHEME: &'static str = "macworp-file";

    /// Start of the addresses of the protocol, as the webview of the platform forms them: Windows
    /// (WebView2) maps a custom scheme to `http://<scheme>.localhost`, the others keep it.
    pub fn base_url() -> &'static str {
        if cfg!(windows) {
            "http://macworp-file.localhost"
        } else {
            "macworp-file://localhost"
        }
    }

    /// Protocol that asks the backend at `base_url` as the user holding `jwt`.
    ///
    /// # Arguments
    /// * `base_url` - Base URL of the embedded backend
    /// * `timeout` - Request timeout in seconds
    /// * `jwt` - The JWT of the desktop user
    /// * `runtime` - Runtime to run the requests on
    pub fn new(
        base_url: String,
        timeout: u64,
        jwt: String,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            base_url,
            timeout,
            jwt,
            runtime,
        }
    }

    /// Registers the protocol on the window configuration.
    ///
    /// # Arguments
    /// * `configuration` - The window configuration to add the protocol to
    pub fn register(self, configuration: Config) -> Config {
        configuration.with_asynchronous_custom_protocol(
            Self::SCHEME,
            move |_webview, request, responder: RequestAsyncResponder| {
                let protocol = self.clone();
                self.runtime.spawn(async move {
                    responder.respond(protocol.respond(&request).await);
                });
            },
        )
    }

    /// Project and file an address asks for: `/<project id>/<path>` with a percent-encoded path.
    /// `None` for anything else (no id, no file name, an id that is not a number).
    ///
    /// # Arguments
    /// * `path` - Path of the request address
    fn target(path: &str) -> Option<(i64, PathBuf)> {
        let (id, file) = path.trim_start_matches('/').split_once('/')?;
        let id: i64 = id.parse().ok()?;
        let file = urlencoding::decode(file).ok()?;
        if file.is_empty() {
            return None;
        }
        Some((id, PathBuf::from(file.into_owned())))
    }

    /// The answer to one request.
    ///
    /// # Arguments
    /// * `request` - The request of the page
    async fn respond(&self, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let Some((project_id, path)) = Self::target(request.uri().path()) else {
            return Self::failure(StatusCode::BAD_REQUEST, "Not a project file address");
        };
        let client = Client::new(self.base_url.clone(), self.timeout);
        match client
            .projects()
            .inline_file(&self.jwt, project_id, &path)
            .await
        {
            Ok(Some(file)) => {
                let mut response = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, file.content_type)
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .header(header::CACHE_CONTROL, "no-store");
                if let Some(policy) = file.content_security_policy {
                    response = response.header(header::CONTENT_SECURITY_POLICY, policy);
                }
                response.body(Cow::Owned(file.bytes)).unwrap_or_else(|_| {
                    Self::failure(StatusCode::INTERNAL_SERVER_ERROR, "Bad response")
                })
            }
            Ok(None) => Self::failure(StatusCode::NOT_FOUND, "File not found"),
            Err(error) => {
                tracing::warn!("Failed to serve project file {path:?}: {error}");
                Self::failure(StatusCode::BAD_GATEWAY, &error.to_string())
            }
        }
    }

    /// A plain-text error answer.
    ///
    /// # Arguments
    /// * `status` - Status of the answer
    /// * `message` - Text of the body
    fn failure(status: StatusCode, message: &str) -> Response<Cow<'static, [u8]>> {
        let mut response = Response::new(Cow::Owned(message.as_bytes().to_vec()));
        *response.status_mut() = status;
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Project id and decoded path come out of an address path.
    #[test]
    fn target_has_project_and_decoded_path() {
        assert_eq!(
            ProjectFileProtocol::target("/7/out/a%20b%231.png"),
            Some((7, PathBuf::from("out/a b#1.png")))
        );
    }

    /// Addresses without id, with a wrong id or without a file are refused.
    #[test]
    fn malformed_targets_are_refused() {
        for bad in ["", "/", "/7", "/7/", "/x/file.png", "//file.png"] {
            assert_eq!(ProjectFileProtocol::target(bad), None, "{bad}");
        }
    }
}
