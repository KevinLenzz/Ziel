//! Opt-in OpenAI-compatible transport. The base is the API root, including `/v1` if
//! required by the service. Construction does not connect and tool events are inert data.
//! A stored `ModelKey` includes the canonical API base URL, but never the API key.
//! Changing the base requires explicit model selection; old keys are not sent to it.
//! Cross-origin browser endpoints must allow CORS for the request headers and expose
//! `Retry-After` to report it. Browsers without streaming Fetch get an explicit error.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use url::{Host, Url};

use super::provider::{
    ChatMessage, ChatRequest, ErrorKind, ModelDescriptor, ModelKey, Provider, ProviderError,
    ProviderEvent, ProviderFuture, RetryAction, Role, SseDecoder, decode_models,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const READ_SIZE: usize = 8192;

/// On native, poll this adapter's `Provider` futures only on a blocking worker. The
/// callback methods schedule that work themselves; on Web they spawn local Fetch tasks.
#[derive(Clone)]
pub(super) struct Endpoint {
    base: Url,
    // Request-time copy shared by in-flight requests; never formatted for diagnostics.
    authorization: Option<Arc<str>>,
}

impl Endpoint {
    pub(super) fn new(base: &str, api_key: &str) -> Result<Self, String> {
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
    pub(super) fn rig_parts(&self) -> (String, String) {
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
    pub(super) fn discover(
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
    pub(super) fn chat(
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

    fn url(&self, operation: Operation<'_>) -> String {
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

fn encode_chat<'a>(
    endpoint: &Endpoint,
    model: &ModelKey,
    messages: impl Iterator<Item = (Role, &'a str)>,
) -> Result<String, ProviderError> {
    if model.provider != Provider::id(endpoint) || model.model.trim().is_empty() {
        return Err(error(
            ErrorKind::Rejected,
            "The selected model is not assigned to this endpoint; select a model before sending",
        ));
    }
    let messages: Vec<_> = messages
        .map(|(role, content)| {
            let role = match role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({"role": role, "content": content})
        })
        .collect();
    Ok(json!({"model": model.model, "messages": messages, "stream": true}).to_string())
}

#[derive(Clone, Copy)]
enum Operation<'a> {
    Models,
    Chat(&'a str),
}

impl Operation<'_> {
    fn accept(self) -> &'static str {
        match self {
            Self::Models => "application/json",
            Self::Chat(_) => "text/event-stream",
        }
    }

    fn response_limit(self) -> usize {
        match self {
            Self::Models => 4 * 1024 * 1024,
            Self::Chat(_) => 32 * 1024 * 1024,
        }
    }
}

enum ReadEnd {
    Eof,
    Stopped,
}

fn count_bytes(remaining: &mut usize, count: usize) -> Result<(), ProviderError> {
    *remaining = remaining.checked_sub(count).ok_or_else(|| {
        error(
            ErrorKind::Protocol,
            "Endpoint response exceeds the size limit",
        )
    })?;
    Ok(())
}

fn error(kind: ErrorKind, message: impl Into<String>) -> ProviderError {
    ProviderError {
        kind,
        message: message.into(),
    }
}

fn http_error(status: u16, retry_after: Option<&str>) -> ProviderError {
    let mut message = format!("Endpoint returned HTTP {status}");
    if (300..400).contains(&status) {
        message.push_str("; redirects are disabled");
    } else if status == 429 {
        if let Some(hint) = retry_after.and_then(retry_after_hint) {
            message.push_str(&format!("; Retry-After: {hint}"));
        } else {
            message.push_str("; wait before trying again (no usable Retry-After header)");
        }
    }
    ProviderError::from_http_status(status, message)
}

// Accept delay-seconds or the standard IMF-fixdate form, not arbitrary server text.
fn retry_after_hint(value: &str) -> Option<&str> {
    let value = value.trim_ascii();
    let digits = |s: &str, len| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    if value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok()
    {
        return Some(value);
    }
    if value.len() == 29
        && let [weekday, day, month, year, time, "GMT"] =
            value.split(' ').collect::<Vec<_>>().as_slice()
        && matches!(
            *weekday,
            "Mon," | "Tue," | "Wed," | "Thu," | "Fri," | "Sat," | "Sun,"
        )
        && matches!(
            *month,
            "Jan"
                | "Feb"
                | "Mar"
                | "Apr"
                | "May"
                | "Jun"
                | "Jul"
                | "Aug"
                | "Sep"
                | "Oct"
                | "Nov"
                | "Dec"
        )
        && digits(day, 2)
        && digits(year, 4)
        && let [h, m, s] = time.split(':').collect::<Vec<_>>().as_slice()
        && digits(h, 2)
        && digits(m, 2)
        && digits(s, 2)
    {
        return Some(value);
    }
    None
}

fn decode_catalog(
    endpoint: &Endpoint,
    bytes: &[u8],
) -> Result<Vec<ModelDescriptor>, ProviderError> {
    decode_models(Provider::id(endpoint), bytes)
        .map_err(|err| error(err.kind, "Endpoint did not return a usable model catalog"))
}

fn discovery_error(mut err: ProviderError) -> ProviderError {
    err.message.push_str(match err.retry_action(false) {
        RetryAction::Reconnect => "; check the connection and retry model discovery",
        RetryAction::Backoff => "; retry model discovery after a delay",
        RetryAction::RespectRateLimit => "; retry model discovery after the rate limit clears",
        RetryAction::Stop => "",
    });
    err
}

struct ChatStream<F> {
    decoder: SseDecoder,
    emit: F,
}

impl<F: FnMut(ProviderEvent)> ChatStream<F> {
    fn new(emit: F) -> Self {
        Self {
            decoder: SseDecoder::default(),
            emit,
        }
    }

    fn push(&mut self, chunk: &[u8]) -> bool {
        for event in self.decoder.push(chunk) {
            let terminal = !event.is_output();
            let event = match event {
                // Service error text can echo credentials or request content. Keep its kind only.
                ProviderEvent::Error(err) => ProviderEvent::Error(error(
                    err.kind,
                    "Endpoint returned an invalid or failed chat stream",
                )),
                event => event,
            };
            self.report(event);
            if terminal {
                return false;
            }
        }
        true
    }

    fn finish(mut self, result: Result<ReadEnd, ProviderError>) {
        let event = match result {
            Err(err) => Some(ProviderEvent::Error(err)),
            Ok(ReadEnd::Eof) => self.decoder.finish(),
            Ok(ReadEnd::Stopped) => None,
        };
        if let Some(event) = event {
            self.report(event);
        }
    }

    fn report(&mut self, mut event: ProviderEvent) {
        if let ProviderEvent::Error(err) = &mut event {
            let emitted_output = self.decoder.has_emitted_output();
            // Even without output, the server may already have processed the POST.
            err.message
                .push_str(match err.retry_action(emitted_output) {
                    RetryAction::Stop if emitted_output => {
                        "; partial output kept; chat was not retried"
                    }
                    RetryAction::Stop => "",
                    _ => "; chat was not retried",
                });
        }
        (self.emit)(event);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::{
        io::Read,
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
    };
    use ureq::{
        Agent,
        config::Config,
        http::{self, Uri, header},
        unversioned::{
            resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
            transport::{DefaultConnector, NextTimeout},
        },
    };

    use super::*;

    // ureq-proto's TRACE wire logs include raw Authorization bytes. This is a build-time
    // constraint rather than depending on the host application's runtime logger settings.
    const _: () = assert!(
        log::STATIC_MAX_LEVEL as usize <= log::LevelFilter::Info as usize,
        "provider transport requires log's max_level_info feature (or stricter)",
    );

    #[derive(Debug)]
    struct LoopbackOnly;

    impl Resolver for LoopbackOnly {
        fn resolve(
            &self,
            uri: &Uri,
            config: &Config,
            timeout: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, ureq::Error> {
            let mut result = self.empty();
            for &addr in &DefaultResolver::default().resolve(uri, config, timeout)? {
                if addr.ip().is_loopback() {
                    result.push(addr);
                }
            }
            if result.is_empty() {
                return Err(ureq::Error::HostNotFound);
            }
            Ok(result)
        }
    }

    pub(super) fn receive(
        endpoint: &Endpoint,
        operation: Operation<'_>,
        mut consume: impl FnMut(&[u8]) -> bool,
    ) -> Result<ReadEnd, ProviderError> {
        let config = Config::builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build();
        let agent = if endpoint.base.scheme() == "http" {
            // Even if the OS resolves localhost to another address, no plaintext request leaves loopback.
            Agent::with_parts(config, DefaultConnector::default(), LoopbackOnly)
        } else {
            Agent::new_with_config(config)
        };
        let url = endpoint.url(operation);
        let mut request = http::Request::builder()
            .uri(url)
            .header(header::ACCEPT, operation.accept());
        if let Some(authorization) = &endpoint.authorization {
            let mut value = header::HeaderValue::from_str(authorization)
                .map_err(|_| error(ErrorKind::Rejected, "Invalid authorization header"))?;
            value.set_sensitive(true);
            request = request.header(header::AUTHORIZATION, value);
        }
        let body = match operation {
            Operation::Models => "",
            Operation::Chat(body) => {
                request = request
                    .method(http::Method::POST)
                    .header(header::CONTENT_TYPE, "application/json");
                body
            }
        };
        let request = request
            .body(body)
            .map_err(|_| error(ErrorKind::Rejected, "Could not build endpoint request"))?;
        let mut response = agent.run(request).map_err(|err| match err {
            ureq::Error::Timeout(_) => error(ErrorKind::Disconnected, "Endpoint request timed out"),
            _ => error(
                ErrorKind::Disconnected,
                "Could not connect to the endpoint or read its response headers",
            ),
        })?;
        let status = response.status();
        if !status.is_success() {
            let retry_after = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok());
            return Err(http_error(status.as_u16(), retry_after));
        }
        let mut remaining = operation.response_limit();
        let mut reader = response.body_mut().as_reader();
        let mut buf = [0; READ_SIZE];
        loop {
            let read = reader.read(&mut buf).map_err(|_| {
                error(
                    ErrorKind::Disconnected,
                    "Endpoint response was interrupted or timed out",
                )
            })?;
            if read == 0 {
                return Ok(ReadEnd::Eof);
            }
            count_bytes(&mut remaining, read)?;
            if !consume(&buf[..read]) {
                return Ok(ReadEnd::Stopped);
            }
        }
    }

    // Blocking HTTP jobs may run in parallel, but bursts must not create unbounded threads.
    const MAX_WORKERS: usize = 8;
    static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

    struct WorkerSlot;

    impl WorkerSlot {
        fn reserve() -> Option<Self> {
            ACTIVE_WORKERS
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |active| {
                    (active < MAX_WORKERS).then_some(active + 1)
                })
                .ok()?;
            Some(Self)
        }
    }

    impl Drop for WorkerSlot {
        fn drop(&mut self) {
            ACTIVE_WORKERS.fetch_sub(1, Ordering::Relaxed);
        }
    }

    // Hand off the job only after a successful spawn so failure can still notify the caller.
    pub(super) fn start<T: Send + 'static>(
        job: T,
        run: impl FnOnce(T) + Send + 'static,
    ) -> Result<(), (T, ProviderError)> {
        let Some(slot) = WorkerSlot::reserve() else {
            return Err((
                job,
                error(
                    ErrorKind::Transient,
                    "Endpoint workers are busy; no request was sent",
                ),
            ));
        };
        let worker_error = || {
            error(
                ErrorKind::Transient,
                "Endpoint worker could not start; no request was sent",
            )
        };
        let (tx, rx) = mpsc::channel();
        if thread::Builder::new()
            .name("provider-transport".into())
            .spawn(move || {
                let _slot = slot;
                if let Ok(job) = rx.recv() {
                    run(job);
                }
            })
            .is_err()
        {
            return Err((job, worker_error()));
        }
        tx.send(job).map_err(|err| (err.0, worker_error()))
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::{JsCast, closure::Closure};
    use wasm_bindgen_futures::{JsFuture, js_sys::Uint8Array};
    use web_sys::{
        AbortController, ReadableStreamDefaultReader, ReadableStreamReadResult, ReferrerPolicy,
        Request, RequestCache, RequestCredentials, RequestInit, RequestRedirect, Response, Window,
    };

    use super::*;

    struct Deadline {
        window: Window,
        controller: AbortController,
        timer: i32,
        _on_timeout: Closure<dyn FnMut()>,
    }

    impl Deadline {
        fn new(window: Window) -> Result<Self, ProviderError> {
            let unavailable = |_| {
                error(
                    ErrorKind::Transient,
                    "Could not start browser request deadline",
                )
            };
            let controller = AbortController::new().map_err(unavailable)?;
            let abort = controller.clone();
            let on_timeout = Closure::once(move || abort.abort());
            let timer = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    on_timeout.as_ref().unchecked_ref(),
                    REQUEST_TIMEOUT.as_millis() as i32,
                )
                .map_err(unavailable)?;
            Ok(Self {
                window,
                controller,
                timer,
                _on_timeout: on_timeout,
            })
        }

        fn fetch_error(&self) -> ProviderError {
            let message = if self.controller.signal().aborted() {
                "Endpoint request timed out"
            } else {
                "Browser could not reach or read the endpoint; check CORS, browser network permissions, and redirects"
            };
            error(ErrorKind::Disconnected, message)
        }
    }

    impl Drop for Deadline {
        fn drop(&mut self) {
            self.window.clear_timeout_with_handle(self.timer);
            // Also cancels an unread response on early termination or future cancellation.
            self.controller.abort();
        }
    }

    fn request(
        endpoint: &Endpoint,
        operation: Operation<'_>,
        controller: &AbortController,
    ) -> Result<Request, ProviderError> {
        let init = RequestInit::new();
        init.set_redirect(RequestRedirect::Error);
        init.set_credentials(RequestCredentials::Omit);
        init.set_cache(RequestCache::NoStore);
        init.set_referrer_policy(ReferrerPolicy::NoReferrer);
        init.set_signal(Some(&controller.signal()));
        if let Operation::Chat(body) = operation {
            init.set_method("POST");
            init.set_body_opt_str(Some(body));
        }
        let invalid = |_| {
            error(
                ErrorKind::Rejected,
                "Could not build browser endpoint request",
            )
        };
        let request =
            Request::new_with_str_and_init(&endpoint.url(operation), &init).map_err(invalid)?;
        let headers = request.headers();
        headers.set("Accept", operation.accept()).map_err(invalid)?;
        if matches!(operation, Operation::Chat(_)) {
            headers
                .set("Content-Type", "application/json")
                .map_err(invalid)?;
        }
        if let Some(authorization) = &endpoint.authorization {
            headers
                .set("Authorization", authorization)
                .map_err(invalid)?;
        }
        Ok(request)
    }

    pub(super) async fn receive(
        endpoint: &Endpoint,
        operation: Operation<'_>,
        mut consume: impl FnMut(&[u8]) -> bool,
    ) -> Result<ReadEnd, ProviderError> {
        let window = web_sys::window().ok_or_else(|| {
            error(
                ErrorKind::Rejected,
                "Endpoint access requires a browser window",
            )
        })?;
        let deadline = Deadline::new(window)?;
        let request = request(endpoint, operation, &deadline.controller)?;
        let response: Response = JsFuture::from(deadline.window.fetch_with_request(&request))
            .await
            .map_err(|_| deadline.fetch_error())?
            .dyn_into()
            .map_err(|_| error(ErrorKind::Protocol, "Invalid browser Fetch response"))?;
        if !response.ok() {
            // Cross-origin services must explicitly expose Retry-After to Fetch.
            let retry_after = response.headers().get("Retry-After").ok().flatten();
            return Err(http_error(response.status(), retry_after.as_deref()));
        }
        // No arrayBuffer()/text() fallback: those would buffer an unbounded response before
        // Rust could enforce its size limit. Tell users when streaming Fetch is unavailable.
        let unavailable = || {
            error(
                ErrorKind::Protocol,
                "Endpoint returned no readable Fetch response stream",
            )
        };
        let body = response.body().ok_or_else(unavailable)?;
        let reader = ReadableStreamDefaultReader::new(&body).map_err(|_| unavailable())?;
        let mut remaining = operation.response_limit();
        let mut buf = [0; READ_SIZE];
        loop {
            // The standard reader resolves to a plain object with `done` and `value` fields.
            let result: ReadableStreamReadResult = JsFuture::from(reader.read())
                .await
                .map_err(|_| deadline.fetch_error())?
                .unchecked_into();
            if result.get_done() == Some(true) {
                return Ok(ReadEnd::Eof);
            }
            let bytes: Uint8Array = result.get_value().dyn_into().map_err(|_| {
                error(
                    ErrorKind::Protocol,
                    "Expected bytes from the browser response stream",
                )
            })?;
            let end = bytes.length();
            count_bytes(&mut remaining, end as usize)?;
            let mut pos = 0;
            while pos < end {
                let next = (pos + READ_SIZE as u32).min(end);
                let part = &mut buf[..(next - pos) as usize];
                bytes.subarray(pos, next).copy_to(part);
                if !consume(part) {
                    return Ok(ReadEnd::Stopped);
                }
                pos = next;
            }
        }
    }

    #[cfg(test)]
    #[wasm_bindgen_test::wasm_bindgen_test]
    async fn chat_callback_rejects_a_key_from_another_base() {
        let original = Endpoint::new("https://example.test/v1", "").unwrap();
        let replacement = Endpoint::new("http://127.0.0.1:1/v1", "").unwrap();
        let key = ModelKey::new(Provider::id(&original), "shared-model");
        let (send, events) = std::sync::mpsc::channel();
        replacement.chat(
            key,
            vec![(Role::User, "old history".into())],
            move |event| {
                let _ = send.send(event);
            },
        );
        JsFuture::from(wasm_bindgen_futures::js_sys::Promise::resolve(
            &wasm_bindgen::JsValue::UNDEFINED,
        ))
        .await
        .unwrap();
        assert!(
            matches!(events.try_recv().unwrap(), ProviderEvent::Error(err) if err.kind == ErrorKind::Rejected)
        );
        assert_eq!(
            events.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
    }

    #[cfg(test)]
    #[wasm_bindgen_test::wasm_bindgen_test]
    async fn fetch_request_disables_redirects_and_ambient_credentials() {
        let endpoint = Endpoint::new("https://example.test/v1", "test-key").unwrap();
        let controller = AbortController::new().unwrap();
        let models = request(&endpoint, Operation::Models, &controller).unwrap();
        assert_eq!(models.method(), "GET");
        assert_eq!(models.url(), "https://example.test/v1/models");
        assert_eq!(models.redirect(), RequestRedirect::Error);
        assert_eq!(models.credentials(), RequestCredentials::Omit);
        assert_eq!(models.cache(), RequestCache::NoStore);
        assert_eq!(
            models.headers().get("Authorization").unwrap().as_deref(),
            Some("Bearer test-key")
        );

        let endpoint = Endpoint::new("http://127.0.0.1:9000/v1/", "").unwrap();
        let chat = request(&endpoint, Operation::Chat("{\"stream\":true}"), &controller).unwrap();
        assert_eq!(chat.method(), "POST");
        assert_eq!(chat.url(), "http://127.0.0.1:9000/v1/chat/completions");
        let headers = chat.headers();
        assert_eq!(headers.get("Authorization").unwrap(), None);
        assert_eq!(
            headers.get("Content-Type").unwrap().as_deref(),
            Some("application/json")
        );
        assert_eq!(
            headers.get("Accept").unwrap().as_deref(),
            Some("text/event-stream")
        );
        let body = JsFuture::from(chat.text().unwrap()).await.unwrap();
        assert_eq!(body.as_string().as_deref(), Some("{\"stream\":true}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_absolute_https_and_loopback_http_are_valid_bases() {
        for allowed in [
            "https://example.test/v1",
            "HTTPS://example.test",
            "http://localhost:8000/api/v1/",
            "http://127.0.0.2:8000/v1",
            "http://[::1]:8000/v1",
        ] {
            assert!(Endpoint::new(allowed, "test-key").is_ok(), "{allowed}");
        }
        for rejected in [
            "example.test/v1",
            "//example.test/v1",
            "https:example.test/v1",
            "https:///example.test/v1",
            "ftp://example.test/v1",
            "http://example.test/v1",
            "http://localhost.example.test",
            "http://192.168.0.1/v1",
            "http://[::]/v1",
            "https://user:password@example.test/v1",
            "https://@example.test/v1",
            "https://example.test/v1?token=query",
            "https://example.test/v1#fragment",
            "https://example.test\\v1",
            "https://exam\nple.test/v1",
        ] {
            assert!(Endpoint::new(rejected, "test-key").is_err(), "{rejected}");
        }
        assert!(Endpoint::new("https://example.test/v1", "bad\r\nkey").is_err());
        assert!(Endpoint::new("https://example.test/v1", " key").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn catalog_namespace_paths_and_chat_json_match() {
        let endpoint = Endpoint::new("https://example.test/api/v1/", "test-key").unwrap();
        assert_eq!(
            endpoint.url(Operation::Models),
            "https://example.test/api/v1/models"
        );
        let models = decode_catalog(&endpoint, br#"{"data":[{"id":"team/model:1"}]}"#).unwrap();
        assert_eq!(models[0].key.provider, Provider::id(&endpoint));

        let body = encode_chat(
            &endpoint,
            &models[0].key,
            [
                (Role::System, "Keep context"),
                (Role::User, "中文\n\"quote\""),
                (Role::Assistant, "Reply"),
            ]
            .into_iter(),
        )
        .unwrap();
        assert_eq!(
            endpoint.url(Operation::Chat(&body)),
            "https://example.test/api/v1/chat/completions"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            json!({
                "model": "team/model:1",
                "messages": [
                    {"role": "system", "content": "Keep context"},
                    {"role": "user", "content": "中文\n\"quote\""},
                    {"role": "assistant", "content": "Reply"},
                ],
                "stream": true,
            })
        );
        for key in [
            ModelKey::new("demo", "some-model"),
            ModelKey::new("compatible", "team/model:1"),
            ModelKey::new(Provider::id(&endpoint), " "),
        ] {
            assert_eq!(
                encode_chat(&endpoint, &key, std::iter::empty())
                    .unwrap_err()
                    .kind,
                ErrorKind::Rejected
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn model_keys_are_bound_to_the_canonical_base_not_the_api_key() {
        let original =
            Endpoint::new("HTTPS://EXAMPLE.test:443/api/../v1///", "original-key").unwrap();
        let same = Endpoint::new("https://example.test/v1", "rotated-key").unwrap();
        assert_eq!(Provider::id(&original), "https://example.test/v1");
        assert_eq!(Provider::id(&original), Provider::id(&same));
        let catalog = br#"{"data":[{"id":"shared-model"}]}"#;
        let original_key = &decode_catalog(&original, catalog).unwrap()[0].key;
        assert_eq!(
            serde_json::to_value(original_key).unwrap(),
            json!({
                "provider": "https://example.test/v1",
                "model": "shared-model",
            })
        );
        assert!(encode_chat(&same, original_key, std::iter::empty()).is_ok());
        for other in [
            "https://other.test/v1",
            "https://example.test:8443/v1",
            "https://example.test/v2",
        ] {
            let replacement = Endpoint::new(other, "replacement-key").unwrap();
            let models = decode_catalog(&replacement, catalog).unwrap();
            assert_eq!(models[0].key.model, original_key.model);
            assert_ne!(&models[0].key, original_key);
            let err = encode_chat(&replacement, original_key, std::iter::empty()).unwrap_err();
            assert_eq!(err.kind, ErrorKind::Rejected);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn termination_is_single_and_errors_do_not_echo_service_text() {
        let mut events = Vec::new();
        let mut stream = ChatStream::new(|event| events.push(event));
        assert!(stream.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n"));
        assert!(!stream.push(b"data: [DONE]\n\ndata: [DONE]\n\n"));
        stream.finish(Ok(ReadEnd::Stopped));
        assert_eq!(
            events,
            [
                ProviderEvent::Token("hello".into()),
                ProviderEvent::Done {
                    finish_reason: None
                }
            ]
        );

        events.clear();
        let mut stream = ChatStream::new(|event| events.push(event));
        assert!(!stream.push(b"data: {\"error\":{\"message\":\"echoed-key\"}}\n\n"));
        stream.finish(Ok(ReadEnd::Stopped));
        assert!(
            matches!(events.as_slice(), [ProviderEvent::Error(err)] if !err.message.contains("echoed-key"))
        );

        events.clear();
        let stream = ChatStream::new(|event| events.push(event));
        stream.finish(Ok(ReadEnd::Eof));
        assert!(
            matches!(events.as_slice(), [ProviderEvent::Error(err)] if err.kind == ErrorKind::Disconnected)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn retry_guidance_preserves_partial_chat_and_rate_limit_hints() {
        let limited = discovery_error(http_error(429, Some("120")));
        assert!(limited.message.contains("Retry-After: 120"));
        assert!(
            limited
                .message
                .contains("retry model discovery after the rate limit clears")
        );
        let unavailable = discovery_error(http_error(503, None));
        assert!(
            unavailable
                .message
                .contains("retry model discovery after a delay")
        );
        let rejected = http_error(401, None);
        assert_eq!(discovery_error(rejected.clone()), rejected);

        let mut events = Vec::new();
        let mut stream = ChatStream::new(|event| events.push(event));
        assert!(stream.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n"));
        stream.finish(Ok(ReadEnd::Eof));
        assert!(
            matches!(events.as_slice(), [ProviderEvent::Token(_), ProviderEvent::Error(err)] if err.message.contains("partial output kept; chat was not retried"))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rate_limit_hint_and_body_limit() {
        for hint in ["120", "Wed, 21 Oct 2015 07:28:00 GMT"] {
            let limited = http_error(429, Some(hint));
            assert_eq!(limited.kind, ErrorKind::RateLimited);
            assert!(limited.message.contains(hint));
        }
        assert!(
            !http_error(429, Some("echoed-key\n"))
                .message
                .contains("echoed-key")
        );
        let mut remaining = 5;
        assert!(count_bytes(&mut remaining, 5).is_ok());
        assert_eq!(
            count_bytes(&mut remaining, 1).unwrap_err().kind,
            ErrorKind::Protocol
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod loopback {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::{TcpListener, TcpStream},
            sync::mpsc,
            thread,
        };

        use super::*;

        const WAIT: Duration = Duration::from_secs(5);

        fn request(listener: TcpListener) -> (String, TcpStream) {
            let (socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(WAIT)).unwrap();
            let mut reader = BufReader::new(socket);
            let mut headers = String::new();
            loop {
                let len = headers.len();
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
                if &headers[len..] == "\r\n" {
                    break;
                }
            }
            let headers = headers.to_ascii_lowercase();
            if let Some(length) = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
            {
                let mut body = vec![0; length.parse().unwrap()];
                reader.read_exact(&mut body).unwrap();
            }
            (headers, reader.into_inner())
        }

        #[test]
        fn worker_delivers_a_token_before_the_server_finishes() {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = Endpoint::new(
                &format!("http://{}/v1", server.local_addr().unwrap()),
                "test-key",
            )
            .unwrap();
            let (allow_done, wait_for_token) = mpsc::channel();
            let server = thread::spawn(move || {
                let (headers, mut socket) = request(server);
                assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
                assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
                assert!(headers.contains("\r\ncontent-type: application/json\r\n"));
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n").unwrap();
                wait_for_token.recv_timeout(WAIT).unwrap();
                socket
                    .write_all(b"data: [DONE]\n\ndata: [DONE]\n\n")
                    .unwrap();
            });
            let (send, events) = mpsc::channel();
            endpoint.chat(
                ModelKey::new(Provider::id(&endpoint), "model"),
                vec![(Role::User, "hello".into())],
                move |event| {
                    let _ = send.send(event);
                },
            );
            assert_eq!(
                events.recv_timeout(WAIT).unwrap(),
                ProviderEvent::Token("hello".into())
            );
            allow_done.send(()).unwrap();
            assert_eq!(
                events.recv_timeout(WAIT).unwrap(),
                ProviderEvent::Done {
                    finish_reason: None
                }
            );
            assert_eq!(
                events.recv_timeout(WAIT),
                Err(mpsc::RecvTimeoutError::Disconnected)
            );
            server.join().unwrap();
        }

        #[test]
        fn an_old_catalog_key_does_not_connect_to_a_replacement_endpoint() {
            let original = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = TcpListener::bind("127.0.0.1:0").unwrap();
            target.set_nonblocking(true).unwrap();
            let endpoint = Endpoint::new(
                &format!("http://{}/v1/", original.local_addr().unwrap()),
                "",
            )
            .unwrap();
            let server = thread::spawn(move || {
                let (headers, mut socket) = request(original);
                assert!(headers.starts_with("get /v1/models http/1.1\r\n"));
                let body = r#"{"data":[{"id":"shared-model"}]}"#;
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let (send, result) = mpsc::channel();
            endpoint.discover(move |result| {
                let _ = send.send(result);
            });
            let mut models = result.recv_timeout(WAIT).unwrap().unwrap();
            let key = models.remove(0).key;
            assert_eq!(key.provider, Provider::id(&endpoint));
            server.join().unwrap();

            let replacement =
                Endpoint::new(&format!("http://{}/v1", target.local_addr().unwrap()), "").unwrap();
            let (send, events) = mpsc::channel();
            replacement.chat(
                key,
                vec![(Role::User, "old session history".into())],
                move |event| {
                    let _ = send.send(event);
                },
            );
            assert!(
                matches!(events.recv_timeout(WAIT).unwrap(), ProviderEvent::Error(err) if err.kind == ErrorKind::Rejected)
            );
            assert_eq!(
                events.recv_timeout(WAIT),
                Err(mpsc::RecvTimeoutError::Disconnected)
            );
            assert_eq!(
                target.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }

        #[test]
        fn discovery_does_not_follow_redirects() {
            let original = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = TcpListener::bind("127.0.0.1:0").unwrap();
            target.set_nonblocking(true).unwrap();
            let endpoint = Endpoint::new(
                &format!("http://{}/v1", original.local_addr().unwrap()),
                "test-key",
            )
            .unwrap();
            let target_addr = target.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (headers, mut socket) = request(original);
                assert!(headers.starts_with("get /v1/models http/1.1\r\n"));
                write!(socket, "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target_addr}/elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            });
            let (send, result) = mpsc::channel();
            endpoint.discover(move |result| {
                let _ = send.send(result);
            });
            let err = result.recv_timeout(WAIT).unwrap().unwrap_err();
            assert_eq!(err.kind, ErrorKind::Rejected);
            assert!(err.message.contains("HTTP 307"));
            assert_eq!(
                target.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            server.join().unwrap();
        }
    }
}
