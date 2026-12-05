use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::{JsFuture, js_sys::Uint8Array};
use web_sys::{
    AbortController, ReadableStreamDefaultReader, ReadableStreamReadResult, ReferrerPolicy,
    Request, RequestCache, RequestCredentials, RequestInit, RequestRedirect, Response, Window,
};

use super::protocol::{Operation, ReadEnd, count_bytes, error, http_error};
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
