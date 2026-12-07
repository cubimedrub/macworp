//! Reading size-limited files from a hub location.

use std::{path::PathBuf, time::Duration};

use super::location::HubLocation;

/// Seconds to wait after a rate limit answer without a `Retry-After` header.
const DEFAULT_BACKOFF_SECONDS: u64 = 300;

/// Most redirects followed (each one must stay on https).
const MAX_REDIRECTS: usize = 5;

/// A failed read: the message, and for rate limit answers the time to wait before the next try.
#[derive(Debug)]
pub struct Failure {
    /// What went wrong
    pub message: String,
    /// No new request before this much time has passed
    pub backoff: Option<Duration>,
}

impl Failure {
    /// A failure without backoff.
    ///
    /// # Arguments
    /// * `message` - what went wrong
    fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            backoff: None,
        }
    }
}

/// Where the files come from.
pub enum Source {
    /// Fetched over https below a base URL
    Remote {
        /// Client with a timeout and an https-only redirect policy
        client: reqwest::Client,
        /// Base URL without trailing `/`
        base: String,
    },
    /// Read from a local directory
    Directory(PathBuf),
}

impl Source {
    /// Creates the reader for a location.
    ///
    /// # Arguments
    /// * `location` - the validated hub location
    pub fn new(location: &HubLocation) -> Self {
        match location {
            HubLocation::Remote(base) => Self::remote(base.clone()),
            HubLocation::Directory(path) => Self::Directory(path.clone()),
        }
    }

    /// A reader for a base URL. Public to the crate so tests can use a plain-http local server;
    /// configuration only ever yields https bases ([`HubLocation::parse`]).
    ///
    /// # Arguments
    /// * `base` - base URL without trailing `/`
    pub(crate) fn remote(base: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("macworp-backend")
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.url().scheme() == "https" && attempt.previous().len() < MAX_REDIRECTS {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .unwrap_or_default();
        Self::Remote { client, base }
    }

    /// Whether files are fetched over the network (and so cached).
    pub fn is_remote(&self) -> bool {
        matches!(self, Self::Remote { .. })
    }

    /// Reads one file, never more than `limit` bytes: a larger file is refused (remote bodies
    /// are counted while streaming, so a server cannot make the backend buffer more).
    ///
    /// # Arguments
    /// * `path` - file below the hub base, e.g. `index.json` or `entries/<id>.json`; built by
    ///   the caller from validated ids only
    /// * `limit` - largest accepted size in bytes
    pub async fn read(&self, path: &str, limit: usize) -> Result<Vec<u8>, Failure> {
        match self {
            Self::Remote { client, base } => {
                Self::fetch(client, &format!("{base}/{path}"), limit).await
            }
            Self::Directory(directory) => {
                let file = directory.join(path);
                let metadata = tokio::fs::metadata(&file)
                    .await
                    .map_err(|e| Failure::plain(format!("{}: {e}", file.display())))?;
                if metadata.len() > limit as u64 {
                    return Err(Failure::plain("file too large"));
                }
                tokio::fs::read(&file)
                    .await
                    .map_err(|e| Failure::plain(format!("{}: {e}", file.display())))
            }
        }
    }

    /// Downloads a URL with a size limit.
    ///
    /// # Arguments
    /// * `client` - the client to use
    /// * `url` - the file's address
    /// * `limit` - largest accepted size in bytes
    async fn fetch(client: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>, Failure> {
        let mut response = client
            .get(url)
            .send()
            .await
            .map_err(|e| Failure::plain(e.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            let backoff = (status == reqwest::StatusCode::TOO_MANY_REQUESTS
                || status == reqwest::StatusCode::FORBIDDEN)
                .then(|| {
                    Duration::from_secs(
                        response
                            .headers()
                            .get(reqwest::header::RETRY_AFTER)
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| value.parse::<u64>().ok())
                            .unwrap_or(DEFAULT_BACKOFF_SECONDS),
                    )
                });
            return Err(Failure {
                message: format!("HTTP {status}"),
                backoff,
            });
        }
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(Failure::plain("file too large"));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| Failure::plain(e.to_string()))?
        {
            if body.len() + chunk.len() > limit {
                return Err(Failure::plain("file too large"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}
