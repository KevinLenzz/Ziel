//! Shared plumbing for Rhai HTTP adapters (web search/fetch and speech input).
//!
//! Adapters only build a request and parse a response; Rust owns URL policy and
//! networking. Native uses ureq on a worker thread, wasm uses Fetch. Keeping the
//! policy and error handling here means both adapter families reject plain HTTP
//! and oversized responses identically.

#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
use std::time::Duration;

use rhai::{Dynamic, Engine};

pub(crate) mod editor;
pub(crate) mod ui;

pub(crate) const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// A fully built outbound request. The body is bytes because speech adapters
/// upload recorded audio while search adapters send UTF-8 JSON.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Rhai engine shared by web and speech adapters. The expression-depth budget is
/// raised because built-in adapters nest maps inside loops and conditionals.
pub(crate) fn make_engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_max_expr_depths(128, 64);
    engine.register_fn(
        "parse_json",
        |text: &str| -> Result<Dynamic, Box<rhai::EvalAltResult>> {
            let value: serde_json::Value = serde_json::from_str(text).map_err(|error| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    error.to_string().into(),
                    rhai::Position::NONE,
                ))
            })?;
            rhai::serde::to_dynamic(value)
        },
    );
    engine.register_fn(
        "json_encode",
        |value: Dynamic| -> Result<String, Box<rhai::EvalAltResult>> {
            let json = rhai::serde::from_dynamic::<serde_json::Value>(&value)?;
            serde_json::to_string(&json).map_err(|error| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    error.to_string().into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );
    engine.register_fn("url_encode", |text: &str| -> String {
        url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
    });
    engine.register_fn("strip_html", |html: &str| -> String { strip_html(html) });
    // wasm may execute a user-configured online parser with the browser's JS
    // engine. Native builds deliberately contain no JS engine; the same call
    // returns an actionable error instead of silently doing nothing.
    #[cfg(target_arch = "wasm32")]
    engine.register_fn(
        "eval_js",
        |url: &str, input: &str| -> Result<String, Box<rhai::EvalAltResult>> {
            eval_js_web(url, input)
        },
    );
    #[cfg(not(target_arch = "wasm32"))]
    engine.register_fn(
        "eval_js",
        |_url: &str, _input: &str| -> Result<String, Box<rhai::EvalAltResult>> {
            Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                "native 构建不内置 JS 引擎；请改用 request/parse，或在 wasm 中使用 eval_js".into(),
                rhai::Position::NONE,
            )))
        },
    );
    engine
}

/// Provider endpoints must be HTTPS, except loopback for local development.
/// Credentials embedded in the URL are rejected because they would be logged
/// and cannot be rotated like the API-key field.
pub(crate) fn validate_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|error| format!("Invalid URL: {error}"))?;
    let loopback = match parsed.host() {
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if parsed.scheme() != "https" && !(parsed.scheme() == "http" && loopback) {
        return Err("Provider URLs must use HTTPS (plain HTTP only for localhost)".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Provider URLs must not contain credentials".into());
    }
    Ok(())
}

/// Browser-only `eval_js` implementation. The fetched script runs in the page
/// global scope, so only trusted URLs should be configured. It is intentionally
/// synchronous (the Rhai adapter contract is synchronous); this blocks the UI
/// while the script runs and must stay small and bounded.
#[cfg(target_arch = "wasm32")]
fn eval_js_web(url: &str, input: &str) -> Result<String, Box<rhai::EvalAltResult>> {
    const MAX_SCRIPT_BYTES: usize = 1024 * 1024;
    let runtime_error = |message: String| {
        Box::new(rhai::EvalAltResult::ErrorRuntime(
            message.into(),
            rhai::Position::NONE,
        ))
    };
    validate_url(url).map_err(runtime_error)?;
    let request =
        web_sys::XmlHttpRequest::new().map_err(|_| runtime_error("无法创建 XHR".into()))?;
    request
        .open_with_async("GET", url, false)
        .map_err(|_| runtime_error("无法打开在线 JS 地址".into()))?;
    request
        .send()
        .map_err(|_| runtime_error("获取在线 JS 失败（检查 CORS 与网络）".into()))?;
    let status = request
        .status()
        .map_err(|_| runtime_error("在线 JS 请求没有状态码".into()))?;
    if !(200..300).contains(&status) {
        return Err(runtime_error(format!("在线 JS 返回 HTTP {status}")));
    }
    let source = request
        .response_text()
        .map_err(|_| runtime_error("在线 JS 响应不是文本".into()))?
        .unwrap_or_default();
    if source.len() > MAX_SCRIPT_BYTES {
        return Err(runtime_error("在线 JS 超过 1 MiB".into()));
    }
    let input = serde_json::to_string(input)
        .map_err(|error| runtime_error(format!("无法编码 eval_js 输入：{error}")))?;
    let code = format!(
        "(function(){{ {source}\n; if (typeof parse === 'function') return parse({input}); \
         if (typeof main === 'function') return main({input}); \
         throw new Error('parser script must define parse(input) or main(input)'); }})()"
    );
    let value = js_sys::eval(&code)
        .map_err(|error| runtime_error(format!("在线 JS 执行失败：{error:?}")))?;
    if let Some(text) = value.as_string() {
        return Ok(text);
    }
    match js_sys::JSON::stringify(&value) {
        Ok(json) => Ok(json.as_string().unwrap_or_default()),
        Err(_) => Ok(String::new()),
    }
}

/// Compile a Rhai adapter and require the contract functions before a save.
/// Every API surface uses this so a new adapter type cannot ship with a weaker
/// check than the existing web, speech, image and document adapters.
pub(crate) fn check_script(script: &str, required: &[&str]) -> Result<(), String> {
    let engine = make_engine();
    let ast = engine
        .compile(script)
        .map_err(|error| format!("syntax error: {error}"))?;
    for name in required {
        if !ast.iter_functions().any(|function| function.name == *name) {
            return Err(format!("missing function {name}"));
        }
    }
    Ok(())
}

/// Very small HTML-to-text helper used by the plain fetch adapter. It strips
/// tags, decodes the five XML entities, and collapses whitespace; it is not a
/// full HTML parser and scripts may replace it for provider-specific pages.
fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Runs one request on a blocking worker. Redirects are disabled so an adapter
/// cannot be steered to a host that the URL policy did not approve.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn send_blocking(request: &Request, timeout: Duration) -> Result<(u16, String), String> {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let method = if request.method == "POST" {
        ureq::http::Method::POST
    } else {
        ureq::http::Method::GET
    };
    let mut builder = ureq::http::Request::builder()
        .method(method)
        .uri(request.url.as_str());
    for (name, value) in &request.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let http_request = builder
        .body(request.body.as_slice())
        .map_err(|error| format!("Could not build request: {error}"))?;
    let mut response = agent
        .run(http_request)
        .map_err(|error| format!("Request failed: {error}"))?;
    let status = response.status().as_u16();
    let mut body = String::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_RESPONSE_BYTES as u64)
        .read_to_string(&mut body)
        .map_err(|error| format!("Could not read response: {error}"))?;
    if !(200..300).contains(&status) {
        return Err(format!(
            "HTTP {status}: {}",
            body.chars().take(300).collect::<String>()
        ));
    }
    Ok((status, body))
}

/// Browser build. Fetch cannot hide missing CORS headers, so provider endpoints
/// must allow the page origin; credentials are omitted because auth travels in
/// adapter-built headers or the URL.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn send_web(
    request: &Request,
    _timeout: Duration,
) -> Result<(u16, String), String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or("Browser window is unavailable")?;
    let init = web_sys::RequestInit::new();
    init.set_method(&request.method);
    init.set_credentials(web_sys::RequestCredentials::Omit);
    init.set_redirect(web_sys::RequestRedirect::Error);
    if !request.body.is_empty() {
        let bytes = js_sys::Uint8Array::from(request.body.as_slice());
        init.set_body(&bytes.into());
    }
    let browser_request = web_sys::Request::new_with_str_and_init(&request.url, &init)
        .map_err(|_| "Could not build the browser request".to_owned())?;
    for (name, value) in &request.headers {
        browser_request
            .headers()
            .set(name, value)
            .map_err(|_| format!("Could not set request header {name}"))?;
    }
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&browser_request))
        .await
        .map_err(|_| "Request failed (check CORS and the network)".to_owned())?
        .dyn_into()
        .map_err(|_| "Invalid browser response".to_owned())?;
    let status = response.status();
    let text = JsFuture::from(
        response
            .text()
            .map_err(|_| "Response has no body".to_owned())?,
    )
    .await
    .map_err(|_| "Could not read the response body".to_owned())?
    .as_string()
    .ok_or("Response body is not text")?;
    if text.len() > MAX_RESPONSE_BYTES {
        return Err("Response is too large".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "HTTP {status}: {}",
            text.chars().take(300).collect::<String>()
        ));
    }
    Ok((status, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_adapter_guide_lists_bindings_and_config_fields() {
        let guides = [
            ("web", crate::websearch::ADAPTER_GUIDE),
            ("voice", crate::voice::VOICE_GUIDE),
            ("image", crate::vision::ADAPTER_GUIDE),
            ("document", crate::documents::ADAPTER_GUIDE),
        ];
        for (name, guide) in guides {
            for needle in [
                "request(ctx)",
                "parse(ctx",
                "parse_json",
                "json_encode",
                "url_encode",
                "strip_html",
                "eval_js",
                "api_key",
                "endpoint",
            ] {
                assert!(guide.contains(needle), "{name} guide missing {needle:?}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn adapter_check_requires_the_contract_functions() {
        assert!(
            check_script(
                "fn request(ctx) { #{} } fn parse(ctx, response) { \"\" }",
                &["request", "parse"]
            )
            .is_ok()
        );
        let missing = check_script("fn request(ctx) { #{} }", &["request", "parse"])
            .expect_err("parse is mandatory");
        assert!(missing.contains("parse"), "{missing}");
        assert!(check_script("fn request(", &["request"]).is_err());
    }
}
