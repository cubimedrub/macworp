//! HTTP provider layer: OpenAI, Anthropic, Gemini and OpenAI-compatible servers through `genai`.

use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use genai::adapter::AdapterKind;
use genai::chat::{ChatRequest, ChatStreamEvent};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ModelSpec, ServiceTarget, WebConfig};
use macworp_core::llm::ProviderKind;
use std::time::Duration;

use super::{Error, LlmBackend, LlmEvent, LlmRequest, Provider};

/// Seconds to establish the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Seconds without any data before a request is given up; generous because a local model may
/// need minutes to load or to start answering.
const READ_TIMEOUT: Duration = Duration::from_secs(300);
/// Seconds one whole request may take.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(900);

/// An LLM reached over HTTP.
pub struct HttpLlm {
    /// The provider to talk to
    provider: Provider,
    /// The client of the provider crate, with the timeouts set
    client: Client,
}

impl HttpLlm {
    /// Creates the client for a provider: timeouts, the provider's key and, for a self-hosted
    /// server, its base URL.
    ///
    /// # Arguments
    /// * `provider` - The provider to talk to
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when the client cannot be built.
    pub fn new(provider: Provider) -> Result<Self, Error> {
        let restriction = provider.restriction().cloned();
        let mut web_config = WebConfig::default()
            .with_connect_timeout(CONNECT_TIMEOUT)
            .with_timeout(TOTAL_TIMEOUT);
        web_config.read_timeout = Some(READ_TIMEOUT);
        // The key is always handed over explicitly: without a resolver the provider crate would
        // read keys such as `OPENAI_API_KEY` from the backend's environment. A server without
        // authentication accepts any bearer value.
        let key = provider.api_key().unwrap_or("none").to_string();
        let mut builder = Client::builder()
            .with_web_config(web_config)
            .with_auth_resolver_fn(move |_: ModelIden| {
                Ok(Some(AuthData::from_single(key.clone())))
            });
        if let Some(mut base_url) = provider.base_url().map(str::to_string) {
            if !base_url.ends_with('/') {
                base_url.push('/');
            }
            builder = builder.with_service_target_resolver_fn(move |mut target: ServiceTarget| {
                target.endpoint = Endpoint::from_owned(base_url.clone());
                Ok(target)
            });
        }
        if let Some(policy) = &restriction {
            // An address typed by a user: no connection into a blocked network, whatever the
            // name resolves to later, and no redirect that leads there
            if let Some(url) = provider.base_url() {
                policy.check_address(url)?;
            }
            builder = builder.with_reqwest(policy.client()?);
        }
        let client = builder.build().map_err(Error::from_provider)?;
        Ok(Self { provider, client })
    }

    /// The provider crate's name of this provider's API.
    fn adapter_kind(&self) -> AdapterKind {
        match self.provider.kind() {
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible => AdapterKind::OpenAI,
            ProviderKind::Anthropic => AdapterKind::Anthropic,
            ProviderKind::Gemini => AdapterKind::Gemini,
            ProviderKind::Mistral => AdapterKind::Mistral,
            ProviderKind::OpenRouter => AdapterKind::OpenRouter,
            ProviderKind::GitHubModels => AdapterKind::GithubCopilot,
            ProviderKind::Ollama => AdapterKind::Ollama,
        }
    }
}

impl LlmBackend for HttpLlm {
    fn stream(
        &self,
        request: LlmRequest,
    ) -> BoxFuture<'_, Result<BoxStream<'static, Result<LlmEvent, Error>>, Error>> {
        Box::pin(async move {
            let mut chat = ChatRequest::from_user(request.prompt);
            if let Some(system) = request.system {
                chat = chat.with_system(system);
            }
            let model = ModelIden::new(self.adapter_kind(), self.provider.model().to_string());
            let response = self
                .client
                .exec_chat_stream(ModelSpec::Iden(model), chat, None)
                .await
                .map_err(Error::from_provider)?;
            let events = response.stream.filter_map(|event| async move {
                match event {
                    Ok(ChatStreamEvent::Chunk(chunk)) => Some(Ok(LlmEvent::Text(chunk.content))),
                    Ok(ChatStreamEvent::End(_)) => Some(Ok(LlmEvent::Done)),
                    Ok(_) => None,
                    Err(error) => Some(Err(Error::from_provider(error))),
                }
            });
            // The provider crate reports a refused or failed request as the first item of the
            // stream, so wait for it: a request that cannot start fails here, not later.
            let mut events = events.boxed();
            match events.next().await {
                Some(Err(error)) => Err(error),
                Some(Ok(first)) => Ok(futures_util::stream::once(async { Ok(first) })
                    .chain(events)
                    .boxed()),
                None => Ok(futures_util::stream::empty().boxed()),
            }
        })
    }
}
