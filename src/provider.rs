//! Shared model catalog and provider protocol. Native and browser transports supply bytes and
//! transport failures to adapters; this module does not perform I/O or execute tool calls.

use std::{collections::HashSet, future::Future, pin::Pin};

use serde_json::Value;

use crate::reply_meta::SourceRef;

pub(crate) mod files;
pub(crate) mod transport;

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct ModelKey {
    pub provider: String,
    pub model: String,
}

impl ModelKey {
    pub(super) fn new(provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModelOption {
    pub id: String,
    pub label: String,
}

/// `None` means unknown, not unsupported. An empty option list means known unavailable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ModelCapabilities {
    /// Maximum model context, in tokens.
    pub context_window: Option<u32>,
    pub thinking_levels: Option<Vec<ModelOption>>,
    pub effort_levels: Option<Vec<ModelOption>>,
    pub tools: Option<bool>,
    pub vision: Option<bool>,
    pub caching: Option<bool>,
    pub streaming: Option<bool>,
}

impl ModelCapabilities {
    fn fill_unknown_from(&mut self, fallback: &Self) {
        self.context_window = self.context_window.or(fallback.context_window);
        if self.thinking_levels.is_none() {
            self.thinking_levels.clone_from(&fallback.thinking_levels);
        }
        if self.effort_levels.is_none() {
            self.effort_levels.clone_from(&fallback.effort_levels);
        }
        self.tools = self.tools.or(fallback.tools);
        self.vision = self.vision.or(fallback.vision);
        self.caching = self.caching.or(fallback.caching);
        self.streaming = self.streaming.or(fallback.streaming);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModelDescriptor {
    pub key: ModelKey,
    pub vendor: String,
    pub label: String,
    pub capabilities: ModelCapabilities,
}

/// Reserved namespace for the local demo; real service adapters use other provider IDs.
pub(super) const DEMO_PROVIDER_ID: &str = "demo";

/// Synthetic inventory for exercising model controls without contacting a service.
#[cfg(test)]
pub(super) fn test_catalog() -> Vec<ModelDescriptor> {
    const LOW_MEDIUM: &[(&str, &str)] = &[("low", "低"), ("medium", "中")];
    const LOW_HIGH: &[(&str, &str)] = &[("low", "低"), ("medium", "中"), ("high", "高")];
    const LEVELS: &[(&str, &str)] = &[
        ("low", "低"),
        ("medium", "中"),
        ("high", "高"),
        ("max", "极高"),
    ];
    const DEEPSEEK: &[(&str, &str)] = &[("standard", "标准"), ("deep", "深度")];

    [
        ("OpenAI", "gpt-5.2", "GPT-5.2", LOW_HIGH),
        ("OpenAI", "gpt-5.2-mini", "GPT-5.2 mini", LOW_MEDIUM),
        ("Anthropic", "claude-opus-4.5", "Claude Opus 4.5", LEVELS),
        (
            "Anthropic",
            "claude-sonnet-4.5",
            "Claude Sonnet 4.5",
            LOW_HIGH,
        ),
        ("Google", "gemini-3-pro", "Gemini 3 Pro", LOW_HIGH),
        ("DeepSeek", "deepseek-v3.2", "DeepSeek V3.2", DEEPSEEK),
    ]
    .into_iter()
    .map(|(vendor, id, label, levels)| ModelDescriptor {
        key: ModelKey::new(vendor, id),
        vendor: vendor.into(),
        label: label.into(),
        capabilities: ModelCapabilities {
            thinking_levels: Some(
                levels
                    .iter()
                    .map(|&(id, label)| ModelOption {
                        id: id.into(),
                        label: label.into(),
                    })
                    .collect(),
            ),
            ..ModelCapabilities::default()
        },
    })
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CatalogSource {
    Discovered,
    /// `None` means discovery succeeded but returned no usable entries.
    Fallback(Option<ProviderError>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModelCatalog {
    pub models: Vec<ModelDescriptor>,
    pub source: CatalogSource,
}

/// A nonempty discovery result controls membership and order. A real, same-key fallback
/// may fill unknown capabilities but cannot override advertised values or add stale models.
pub(super) fn resolve_catalog(
    discovery: Result<Vec<ModelDescriptor>, ProviderError>,
    fallback: &[ModelDescriptor],
) -> ModelCatalog {
    match discovery {
        Ok(mut models) if !models.is_empty() => {
            for model in &mut models {
                if let Some(cached) = fallback.iter().find(|entry| entry.key == model.key) {
                    model.capabilities.fill_unknown_from(&cached.capabilities);
                }
            }
            ModelCatalog {
                models,
                source: CatalogSource::Discovered,
            }
        }
        result => ModelCatalog {
            models: fallback.to_vec(),
            source: CatalogSource::Fallback(result.err()),
        },
    }
}

/// OpenAI-compatible `/models` only guarantees identity, not model capabilities. Ignore
/// unusable rows and preserve the first occurrence of each opaque, case-sensitive model ID.
pub(super) fn decode_models(
    provider: &str,
    body: &[u8],
) -> Result<Vec<ModelDescriptor>, ProviderError> {
    let value = decode_json(body)?;
    if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
        return Err(service_error(error));
    }
    let Some(models) = value.get("data").and_then(Value::as_array) else {
        return Err(ProviderError::protocol("Expected a /models data array"));
    };
    let mut seen = HashSet::new();
    Ok(models
        .iter()
        .filter_map(|model| text(model, "id"))
        .filter(|id| !id.trim().is_empty() && seen.insert(*id))
        .map(|id| ModelDescriptor {
            key: ModelKey::new(provider, id),
            vendor: provider.into(),
            label: id.into(),
            capabilities: ModelCapabilities::default(),
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    System,
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ChatMessage<'a> {
    pub role: Role,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ChatRequest<'a> {
    pub model: &'a ModelKey,
    pub messages: &'a [ChatMessage<'a>],
    pub thinking_enabled: Option<bool>,
    pub thinking_level: Option<&'a str>,
    pub effort: Option<&'a str>,
}

pub(super) type ProviderFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Object-safe adapter contract. Futures are local (no `Send` bound), so browser and
/// native adapters can use their own transports and runtimes without leaking them here.
pub(super) trait Provider {
    fn id(&self) -> &str;
    fn discover_models(&self) -> ProviderFuture<'_, Result<Vec<ModelDescriptor>, ProviderError>>;

    /// Emit in order and end with exactly one `Done` or `Error` while the future is driven.
    /// If retrying, suppress intermediate failures and never replay after an output event.
    /// Dropping the future cancels consumption; adapters must cancel or detach their transport.
    fn stream<'a>(
        &'a self,
        request: ChatRequest<'a>,
        emit: &'a mut dyn FnMut(ProviderEvent),
    ) -> ProviderFuture<'a, ()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ToolCallDelta {
    pub index: u64,
    pub id: Option<String>,
    pub name: Option<String>,
    /// Opaque fragment of the argument string. Accumulate by `index`; never execute here.
    pub arguments: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProviderEvent {
    Token(String),
    ThinkingStarted,
    Thinking(String),
    ThinkingEnded,
    ToolCall(ToolCallDelta),
    Usage(Usage),
    /// Web results collected by tools during this run. Metadata, not assistant
    /// text; emitted immediately before the final `Done`.
    Sources(Vec<SourceRef>),
    Done {
        finish_reason: Option<String>,
    },
    Error(ProviderError),
}

impl ProviderEvent {
    pub(super) fn is_output(&self) -> bool {
        !matches!(self, Self::Done { .. } | Self::Error(_) | Self::Sources(_))
    }
}

/// Local-only demo disclaimer. Never forward turns carrying it to a real endpoint,
/// otherwise the model reads it as history and claims to be a demo environment.
pub(super) const DEMO_REPLY_PREFIX: &str = "演示回复（未连接模型服务）：";

pub(super) fn demo_reply(prompt: &str) -> Vec<ProviderEvent> {
    vec![
        ProviderEvent::Token(format!("{DEMO_REPLY_PREFIX}\n\n{prompt}")),
        ProviderEvent::Done {
            finish_reason: None,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ErrorKind {
    Disconnected,
    RateLimited,
    Transient,
    Rejected,
    Protocol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProviderError {
    pub kind: ErrorKind,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RetryAction {
    Reconnect,
    Backoff,
    RespectRateLimit,
    Stop,
}

impl ProviderError {
    /// Classify a status already received by the external transport. Rate-limit scheduling
    /// (including any Retry-After header), backoff and retry budgets belong to the adapter.
    pub(super) fn from_http_status(status: u16, message: impl Into<String>) -> Self {
        let kind = match status {
            429 => ErrorKind::RateLimited,
            408 | 500 | 502 | 503 | 504 | 529 => ErrorKind::Transient,
            _ => ErrorKind::Rejected,
        };
        Self {
            kind,
            message: message.into(),
        }
    }

    /// Reconnecting here means a fresh attempt, not resuming a partial model response.
    /// Never replay a request after any output, including thinking, tool or usage events.
    pub(super) fn retry_action(&self, emitted_output: bool) -> RetryAction {
        if emitted_output {
            return RetryAction::Stop;
        }
        match self.kind {
            ErrorKind::Disconnected => RetryAction::Reconnect,
            ErrorKind::Transient => RetryAction::Backoff,
            ErrorKind::RateLimited => RetryAction::RespectRateLimit,
            ErrorKind::Rejected | ErrorKind::Protocol => RetryAction::Stop,
        }
    }

    fn protocol(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Protocol,
            message: message.into(),
        }
    }
}

/// Incremental OpenAI Chat Completions SSE decoder (choice 0 only). The transport must
/// call `finish` on clean EOF; without `[DONE]` the completion is considered interrupted.
#[derive(Default)]
pub(super) struct SseDecoder {
    line: Vec<u8>,
    data: Vec<u8>,
    event_name: String,
    skip_lf: bool,
    saw_line: bool,
    terminal: bool,
    emitted_output: bool,
    finish_reason: Option<String>,
}

// Bound both partial lines and data accumulated across lines of one event.
const MAX_FRAME_BYTES: usize = 1024 * 1024;

impl SseDecoder {
    pub(super) fn push(&mut self, bytes: &[u8]) -> Vec<ProviderEvent> {
        let mut events = Vec::new();
        for &byte in bytes {
            if self.terminal {
                break;
            }
            if std::mem::take(&mut self.skip_lf) && byte == b'\n' {
                continue;
            }
            let result = match byte {
                b'\r' | b'\n' => {
                    self.skip_lf = byte == b'\r';
                    let result = self.consume_line(&mut events);
                    self.line.clear();
                    result
                }
                _ if self.line.len() == MAX_FRAME_BYTES => Err(frame_too_large()),
                _ => {
                    self.line.push(byte);
                    Ok(())
                }
            };
            if let Err(error) = result {
                self.terminal = true;
                events.push(ProviderEvent::Error(error));
            }
        }
        self.emitted_output |= events.iter().any(ProviderEvent::is_output);
        events
    }

    /// EOF does not dispatch an unterminated SSE event. The error (if any) is emitted once.
    pub(super) fn finish(&mut self) -> Option<ProviderEvent> {
        if std::mem::replace(&mut self.terminal, true) {
            return None;
        }
        Some(ProviderEvent::Error(ProviderError {
            kind: ErrorKind::Disconnected,
            message: "Model stream ended before [DONE]".into(),
        }))
    }

    pub(super) fn has_emitted_output(&self) -> bool {
        self.emitted_output
    }

    fn consume_line(&mut self, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let line = if std::mem::replace(&mut self.saw_line, true) {
            &self.line
        } else {
            self.line
                .strip_prefix(b"\xef\xbb\xbf")
                .unwrap_or(&self.line)
        };
        let line = std::str::from_utf8(line)
            .map_err(|_| ProviderError::protocol("Model stream is not UTF-8"))?;
        if line.is_empty() {
            let result = self.dispatch(events);
            self.data.clear();
            self.event_name.clear();
            return result;
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => {
                self.event_name.clear();
                self.event_name.push_str(value);
            }
            "data" => {
                if self.data.len() + value.len() + 1 > MAX_FRAME_BYTES {
                    return Err(frame_too_large());
                }
                self.data.extend_from_slice(value.as_bytes());
                self.data.push(b'\n');
            }
            _ => {}
        }
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
        let Some(body) = self.data.strip_suffix(b"\n") else {
            return Ok(());
        };
        match self.event_name.as_str() {
            "ping" => return Ok(()),
            "error" => {
                return Err(match decode_json(body) {
                    Ok(value) => service_error(value.get("error").unwrap_or(&value)),
                    Err(_) => ProviderError {
                        kind: ErrorKind::Rejected,
                        message: String::from_utf8_lossy(body).into_owned(),
                    },
                });
            }
            _ => {}
        }
        // JSON whitespace is ASCII; surrounding whitespace is harmless on the terminator.
        match body.trim_ascii() {
            b"" => return Ok(()),
            b"[DONE]" => {
                self.terminal = true;
                events.push(ProviderEvent::Done {
                    finish_reason: self.finish_reason.take(),
                });
                return Ok(());
            }
            _ => {}
        }
        let chunk = decode_json(body)?;
        if let Some(error) = chunk.get("error").filter(|error| !error.is_null()) {
            return Err(service_error(error));
        }
        if !chunk.is_object() {
            return Err(ProviderError::protocol("Expected a chat completion chunk"));
        }
        if let Some(choices) = chunk.get("choices") {
            let choices = choices
                .as_array()
                .ok_or_else(|| ProviderError::protocol("Expected a choices array"))?;
            if let Some(choice) = choices.iter().find(|choice| match choice.get("index") {
                Some(index) => index.as_u64() == Some(0),
                None => choices.len() == 1,
            }) {
                if let Some(reason) = text(choice, "finish_reason") {
                    self.finish_reason = Some(reason.into());
                }
                if let Some(delta) = choice.get("delta") {
                    decode_delta(delta, events)?;
                }
            }
        }
        if let Some(usage) = chunk.get("usage").filter(|usage| usage.is_object()) {
            events.push(ProviderEvent::Usage(Usage {
                input_tokens: usage["prompt_tokens"].as_u64(),
                output_tokens: usage["completion_tokens"].as_u64(),
                total_tokens: usage["total_tokens"].as_u64(),
                cached_input_tokens: usage["prompt_tokens_details"]["cached_tokens"].as_u64(),
                reasoning_tokens: usage["completion_tokens_details"]["reasoning_tokens"].as_u64(),
            }));
        }
        Ok(())
    }
}

fn decode_delta(delta: &Value, events: &mut Vec<ProviderEvent>) -> Result<(), ProviderError> {
    if let Some(thinking) = ["reasoning_content", "reasoning", "thinking"]
        .into_iter()
        .filter_map(|field| text(delta, field))
        .find(|value| !value.is_empty())
    {
        events.push(ProviderEvent::Thinking(thinking.into()));
    }
    if let Some(token) = text(delta, "content").filter(|value| !value.is_empty()) {
        events.push(ProviderEvent::Token(token.into()));
    }
    if let Some(calls) = delta.get("tool_calls").filter(|calls| !calls.is_null()) {
        let calls = calls
            .as_array()
            .ok_or_else(|| ProviderError::protocol("Expected a tool_calls array"))?;
        for call in calls {
            let Some(index) = call["index"].as_u64() else {
                return Err(ProviderError::protocol(
                    "Tool call delta is missing its index",
                ));
            };
            events.push(ProviderEvent::ToolCall(ToolCallDelta {
                index,
                id: text(call, "id").map(str::to_owned),
                name: text(&call["function"], "name").map(str::to_owned),
                arguments: text(&call["function"], "arguments").map(str::to_owned),
            }));
        }
    }
    Ok(())
}

fn decode_json(body: &[u8]) -> Result<Value, ProviderError> {
    serde_json::from_slice(body)
        .map_err(|error| ProviderError::protocol(format!("Invalid provider JSON: {error}")))
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field).and_then(Value::as_str)
}

fn service_error(error: &Value) -> ProviderError {
    let kind = match text(error, "code").or_else(|| text(error, "type")) {
        Some("rate_limit_exceeded" | "rate_limit_error") => ErrorKind::RateLimited,
        Some("server_error" | "overloaded_error") => ErrorKind::Transient,
        _ => ErrorKind::Rejected,
    };
    ProviderError {
        kind,
        message: text(error, "message")
            .or_else(|| error.as_str())
            .unwrap_or("Model service returned an error")
            .into(),
    }
}

fn frame_too_large() -> ProviderError {
    ProviderError::protocol("Model stream event exceeds size limit")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn offline_demo_does_not_claim_to_be_a_model() {
        assert!(
            matches!(demo_reply("测试").as_slice(), [ProviderEvent::Token(text), ProviderEvent::Done { .. }]
            if text.contains("演示") && text.contains("测试"))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn discovery_prefers_live_membership_merging_only_unknown_same_key_capabilities() {
        let mut live = decode_models(
            "remote-a",
            br#"{"data":[{"id":"gpt-5.2","owned_by":"owner"},{"id":"gpt-5.2"},{"id":" "},{"id":"new"},{}]}"#,
        )
        .unwrap();
        assert_eq!(live.len(), 2);
        assert_eq!(live[0].capabilities, ModelCapabilities::default());
        live[0].capabilities.tools = Some(false);
        live[0].capabilities.effort_levels = Some(vec![]);
        let mut known = live[0].clone();
        known.capabilities.context_window = Some(42_000);
        known.capabilities.tools = Some(true);
        known.capabilities.effort_levels = Some(vec![ModelOption {
            id: "high".into(),
            label: "高".into(),
        }]);
        let mut wrong_provider = live[1].clone();
        wrong_provider.key.provider = "remote-b".into();
        wrong_provider.capabilities.context_window = Some(1);
        let catalog = resolve_catalog(Ok(live), &[known, wrong_provider]);
        assert_eq!(catalog.source, CatalogSource::Discovered);
        assert_eq!(catalog.models.len(), 2);
        let first = &catalog.models[0];
        assert_eq!(first.key, ModelKey::new("remote-a", "gpt-5.2"));
        assert_eq!(first.capabilities.context_window, Some(42_000));
        assert_eq!(first.capabilities.tools, Some(false));
        assert_eq!(first.capabilities.effort_levels, Some(vec![]));
        assert_eq!(first.capabilities.thinking_levels, None);
        assert_eq!(catalog.models[1].key.model, "new");
        assert_eq!(catalog.models[1].capabilities.context_window, None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn discovery_empty_and_failure_fall_back_with_distinct_provenance() {
        let cached = decode_models("remote", br#"{"data":[{"id":"known-model"}]}"#).unwrap();
        let empty = resolve_catalog(decode_models("remote", br#"{"data":[]}"#), &[]);
        assert_eq!(empty.source, CatalogSource::Fallback(None));
        assert!(empty.models.is_empty());
        let failure = resolve_catalog(decode_models("remote", br#"{"data":{}}"#), &cached);
        assert!(matches!(
            failure.source,
            CatalogSource::Fallback(Some(ProviderError {
                kind: ErrorKind::Protocol,
                ..
            }))
        ));
        assert_eq!(failure.models, cached);
        assert_eq!(
            decode_models(
                "remote",
                br#"{"error":{"code":"rate_limit_exceeded","message":"slow down"}}"#
            )
            .unwrap_err()
            .kind,
            ErrorKind::RateLimited
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sse_is_chunk_invariant_and_keeps_usage_after_finish_reason() {
        let body = concat!(
            "\u{feff}: hello\r\n\r\n",
            "event: ping\rdata: heartbeat\r\r",
            "data: {\"choices\":[\r\n",
            "data: {\"index\":1,\"delta\":{\"content\":\"ignored\"}},\r\n",
            "data: {\"index\":0,\"delta\":{\"reasoning_content\":\"思考\",\"content\":\"答复\"}}]}\r\n\r\n",
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":9,\"completion_tokens\":4,\"total_tokens\":13,\"prompt_tokens_details\":{\"cached_tokens\":0},\"completion_tokens_details\":{\"reasoning_tokens\":1}}}\n\n",
            "data: [DONE]\r\n\r\ndata: ignored after terminal\n\n",
        );
        let expected = vec![
            ProviderEvent::Thinking("思考".into()),
            ProviderEvent::Token("答复".into()),
            ProviderEvent::ToolCall(ToolCallDelta {
                index: 0,
                id: Some("call_1".into()),
                name: Some("lookup".into()),
                arguments: Some("{".into()),
            }),
            ProviderEvent::ToolCall(ToolCallDelta {
                index: 0,
                id: None,
                name: None,
                arguments: Some("}".into()),
            }),
            ProviderEvent::Usage(Usage {
                input_tokens: Some(9),
                output_tokens: Some(4),
                total_tokens: Some(13),
                cached_input_tokens: Some(0),
                reasoning_tokens: Some(1),
            }),
            ProviderEvent::Done {
                finish_reason: Some("tool_calls".into()),
            },
        ];
        for size in [1, 7, body.len()] {
            let mut decoder = SseDecoder::default();
            let events = body
                .as_bytes()
                .chunks(size)
                .flat_map(|chunk| decoder.push(chunk))
                .collect::<Vec<_>>();
            assert_eq!(events, expected);
            assert!(decoder.has_emitted_output());
            assert_eq!(decoder.finish(), None);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sse_eof_never_dispatches_partial_events_or_replays_output() {
        let mut decoder = SseDecoder::default();
        assert!(decoder.push(b"data: [DONE]\n").is_empty());
        let Some(ProviderEvent::Error(error)) = decoder.finish() else {
            panic!("An unframed terminator is not completion");
        };
        assert_eq!(
            error.retry_action(decoder.has_emitted_output()),
            RetryAction::Reconnect
        );
        assert_eq!(decoder.finish(), None);
        assert!(decoder.push(b"\n").is_empty());

        let mut decoder = SseDecoder::default();
        let events = decoder.push(
            br#"data: {"choices":[{"delta":{"reasoning":"thinking"}}]}

data: {"error":{"code":"rate_limit_exceeded","message":"slow down"}}

"#,
        );
        let [ProviderEvent::Thinking(_), ProviderEvent::Error(error)] = events.as_slice() else {
            panic!("Expected output followed by a terminal error: {events:?}");
        };
        assert_eq!(error.kind, ErrorKind::RateLimited);
        assert_eq!(
            error.retry_action(decoder.has_emitted_output()),
            RetryAction::Stop
        );
        assert_eq!(decoder.finish(), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sse_errors_and_size_limit_are_terminal() {
        for input in [
            b"data: {not json}\n\n".as_slice(),
            b"data: \xff\n\n",
            b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{}]}}]}\n\n",
            &vec![b'a'; MAX_FRAME_BYTES + 1],
        ] {
            let mut decoder = SseDecoder::default();
            assert!(matches!(
                decoder.push(input).as_slice(),
                [ProviderEvent::Error(ProviderError {
                    kind: ErrorKind::Protocol,
                    ..
                })]
            ));
            assert!(decoder.push(b"data: [DONE]\n\n").is_empty());
        }
        let mut decoder = SseDecoder::default();
        assert_eq!(
            decoder.push(
                b"event: error\ndata: {\"message\":\"busy\",\"type\":\"overloaded_error\"}\n\n"
            ),
            vec![ProviderEvent::Error(ProviderError {
                kind: ErrorKind::Transient,
                message: "busy".into()
            })]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn retry_classification_stops_after_output_and_on_permanent_errors() {
        for (status, expected) in [
            (429, RetryAction::RespectRateLimit),
            (503, RetryAction::Backoff),
            (401, RetryAction::Stop),
            (501, RetryAction::Stop),
        ] {
            let error = ProviderError::from_http_status(status, "failure");
            assert_eq!(error.retry_action(false), expected);
            assert_eq!(error.retry_action(true), RetryAction::Stop);
        }
        assert_eq!(
            ProviderError::protocol("malformed event").retry_action(false),
            RetryAction::Stop
        );
        let _: Option<&dyn Provider> = None; // The contract remains usable as a trait object.
    }
}
