use super::protocol::{ChatStream, Operation, decode_catalog, discovery_error, encode_chat, error};
use super::*;

impl Endpoint {
    pub(crate) fn new(base: &str, api_key: &str) -> Result<Self, String> {
        let Some((scheme, rest)) = base.split_once("://") else {
            return Err("Use an absolute HTTPS URL or HTTP loopback URL".into());
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            || authority.is_empty()
            || base
                .bytes()
                .any(|b| b.is_ascii_control() || b == b' ' || b == b'\\')
        {
            return Err("Use an absolute HTTPS URL or HTTP loopback URL".into());
        }
        let base = Url::parse(base).map_err(|_| "Invalid endpoint URL")?;
        if authority.contains('@') || !base.username().is_empty() || base.password().is_some() {
            return Err("Endpoint URL must not contain credentials".into());
        }
        if base.query().is_some() || base.fragment().is_some() {
            return Err("Endpoint URL must not contain a query or fragment".into());
        }
        let loopback = match base.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            Some(Host::Domain(host)) => host == "localhost",
            None => return Err("Endpoint URL must have a host".into()),
        };
        if base.scheme() == "http" && !loopback {
            return Err("Plain HTTP is only allowed for loopback endpoints".into());
        }
        if !api_key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("API key must contain only visible ASCII characters without spaces".into());
        }
        let authorization = (!api_key.is_empty()).then(|| Arc::from(format!("Bearer {api_key}")));
        Ok(Self {
            base,
            authorization,
        })
    }

    /// Base URL and API key for the rig runtime.
    pub(crate) fn rig_parts(&self) -> (String, String) {
        let key = self
            .authorization
            .as_deref()
            .and_then(|value| value.strip_prefix("Bearer "))
            .unwrap_or_default()
            .to_owned();
        (self.base.as_str().trim_end_matches('/').to_owned(), key)
    }

    /// Calls back on the worker or local browser task; a worker-start failure is synchronous.
    /// An empty key omits Authorization.
    pub(crate) fn discover(
        &self,
        callback: impl FnOnce(Result<Vec<ModelDescriptor>, ProviderError>) + Send + 'static,
    ) {
        let job = (self.clone(), callback);
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(((_, callback), err)) = native::start(job, |(endpoint, callback)| {
            futures_lite::future::block_on(endpoint.discover_job(callback));
        }) {
            callback(Err(discovery_error(err)));
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(job.0.discover_job(job.1));
    }

    /// Emits tokens as they arrive, followed by one Done or Error. Does not retry chat POSTs.
    pub(crate) fn chat(
        &self,
        model: ModelKey,
        messages: Vec<(Role, String)>,
        emit: impl FnMut(ProviderEvent) + Send + 'static,
    ) {
        let job = (self.clone(), model, messages, emit);
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(((_, _, _, mut emit), err)) =
            native::start(job, |(endpoint, model, messages, emit)| {
                futures_lite::future::block_on(endpoint.chat_job(model, messages, emit));
            })
        {
            emit(ProviderEvent::Error(err));
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(job.0.chat_job(job.1, job.2, job.3));
    }

    async fn discover_job(
        self,
        callback: impl FnOnce(Result<Vec<ModelDescriptor>, ProviderError>),
    ) {
        let provider: &dyn Provider = &self;
        callback(provider.discover_models().await);
    }

    async fn chat_job(
        self,
        model: ModelKey,
        messages: Vec<(Role, String)>,
        mut emit: impl FnMut(ProviderEvent),
    ) {
        let messages = messages
            .iter()
            .map(|(role, text)| ChatMessage { role: *role, text })
            .collect::<Vec<_>>();
        let provider: &dyn Provider = &self;
        let request = ChatRequest {
            model: &model,
            messages: &messages,
            thinking_enabled: None,
            thinking_level: None,
            effort: None,
        };
        provider.stream(request, &mut emit).await;
    }

    pub(super) fn url(&self, operation: Operation<'_>) -> String {
        let path = match operation {
            Operation::Models => "models",
            Operation::Chat(_) => "chat/completions",
        };
        format!("{}/{path}", Provider::id(self))
    }
}

impl Provider for Endpoint {
    fn id(&self) -> &str {
        self.base.as_str().trim_end_matches('/')
    }

    fn discover_models(&self) -> ProviderFuture<'_, Result<Vec<ModelDescriptor>, ProviderError>> {
        Box::pin(async {
            let mut bytes = Vec::new();
            let collect = |chunk: &[u8]| {
                bytes.extend_from_slice(chunk);
                true
            };
            #[cfg(not(target_arch = "wasm32"))]
            let result = native::receive(self, Operation::Models, collect);
            #[cfg(target_arch = "wasm32")]
            let result = web::receive(self, Operation::Models, collect).await;
            result
                .and_then(|_| decode_catalog(self, &bytes))
                .map_err(discovery_error)
        })
    }

    fn stream<'a>(
        &'a self,
        request: ChatRequest<'a>,
        emit: &'a mut dyn FnMut(ProviderEvent),
    ) -> ProviderFuture<'a, ()> {
        Box::pin(async move {
            // `/models` does not advertise portable request fields for these overrides.
            if request.thinking_enabled.is_some()
                || request.thinking_level.is_some()
                || request.effort.is_some()
            {
                emit(ProviderEvent::Error(error(
                    ErrorKind::Rejected,
                    "This compatible endpoint does not support thinking or effort overrides",
                )));
                return;
            }
            let body = match encode_chat(
                self,
                request.model,
                request.messages.iter().map(|m| (m.role, m.text)),
            ) {
                Ok(body) => body,
                Err(err) => {
                    emit(ProviderEvent::Error(err));
                    return;
                }
            };
            let mut stream = ChatStream::new(emit);
            let operation = Operation::Chat(&body);
            #[cfg(not(target_arch = "wasm32"))]
            let result = native::receive(self, operation, |chunk| stream.push(chunk));
            #[cfg(target_arch = "wasm32")]
            let result = web::receive(self, operation, |chunk| stream.push(chunk)).await;
            stream.finish(result);
        })
    }
}
