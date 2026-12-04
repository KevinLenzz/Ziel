//! Pluggable speech-to-text providers and microphone capture.
//!
//! Like websearch, Rust owns recording, networking and platform differences;
//! each provider stores a user-editable Rhai adapter:
//!
//! ```text
//! request(ctx) -> #{ method, url, headers, body|body_base64|multipart }
//! parse(ctx, #{ status, body }) -> #{ text, error? }
//! ```
//!
//! `ctx` is `#{ endpoint, api_key, language, mime, format, audio_base64,
//! duration_ms }`. Native records 16 kHz mono PCM through PulseAudio/PipeWire or
//! ALSA command-line tools and wraps it in WAV. Browsers use `MediaRecorder`,
//! usually producing WebM/Opus. Both paths hand the adapter the same context, so
//! one script works on both targets.
//!
//! Audio never blocks the UI: native recording runs a child process plus a
//! reader thread, wasm uses asynchronous browser APIs. Transcription requests use
//! the same worker/`spawn_local` split as web search.

use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;
use rhai::{Dynamic, Map, Scope};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_RECORDING: Duration = Duration::from_secs(120);
const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;

pub(crate) const OPENAI_WHISPER: &str = include_str!("../assets/scripts/openai_whisper.rhai");
pub(crate) const DEEPGRAM_LISTEN: &str = include_str!("../assets/scripts/deepgram_listen.rhai");
pub(crate) const VOICE_GUIDE: &str = include_str!("../assets/scripts/voice-adapters-guide.md");

/// One configured speech-to-text provider. The script is stored verbatim in the
/// book so edits survive restarts and the same adapter opens in the editor.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct VoiceProvider {
    pub id: u64,
    pub name: String,
    pub endpoint: String,
    pub api_key: String,
    pub script: String,
}

impl VoiceProvider {
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            name: "New speech provider".into(),
            endpoint: String::new(),
            api_key: String::new(),
            script: OPENAI_WHISPER.into(),
        }
    }
}

/// Providers shown on first run and when an old book without the field loads.
pub(crate) fn default_voice_providers() -> Vec<VoiceProvider> {
    vec![
        VoiceProvider {
            id: 1,
            name: "OpenAI Whisper".into(),
            endpoint: "https://api.openai.com/v1/audio/transcriptions".into(),
            api_key: String::new(),
            script: OPENAI_WHISPER.into(),
        },
        VoiceProvider {
            id: 2,
            name: "Deepgram Listen".into(),
            endpoint: "https://api.deepgram.com/v1/listen".into(),
            api_key: String::new(),
            script: DEEPGRAM_LISTEN.into(),
        },
    ]
}

/// The provider used by the composer microphone. A configured key wins so
/// entering a key immediately selects that provider; otherwise the first
/// provider is kept (a local endpoint may not need a key).
pub(crate) fn active_provider(providers: &[VoiceProvider]) -> Option<&VoiceProvider> {
    providers
        .iter()
        .find(|provider| !provider.api_key.trim().is_empty())
        .or_else(|| providers.first())
}

/// Recorded audio plus the facts an adapter needs to build its upload. `format`
/// is the filename extension expected by most APIs (`wav`, `webm`, `ogg`, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AudioClip {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub format: String,
    pub duration_ms: u64,
}

impl AudioClip {
    fn new(bytes: Vec<u8>, mime: &str, format: &str, duration_ms: u64) -> Option<Self> {
        (!bytes.is_empty()).then(|| Self {
            bytes,
            mime: mime.to_owned(),
            format: format.to_owned(),
            duration_ms,
        })
    }
}

/// Builds a one-second silent WAV used by the settings test button. It validates
/// transport, credentials and parsing without opening the microphone; a valid
/// provider may legitimately return an empty transcript for silence.
pub(crate) fn test_clip() -> AudioClip {
    let pcm = vec![0u8; SAMPLE_RATE as usize * usize::from(CHANNELS) * 2];
    let bytes = wav_from_pcm16(&pcm, SAMPLE_RATE, CHANNELS);
    AudioClip {
        bytes,
        mime: "audio/wav".into(),
        format: "wav".into(),
        duration_ms: 1000,
    }
}

/// Builds a canonical 44-byte WAV header around little-endian PCM16 samples.
/// Recording tools emit raw PCM; wrapping it once here keeps adapters simple.
pub(crate) fn wav_from_pcm16(samples: &[u8], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data_len = (samples.len() & !1) as u32;
    let block_align = channels * 2;
    let byte_rate = sample_rate * u32::from(block_align);
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&samples[..data_len as usize]);
    out
}

/// Builds the HTTP request through the adapter's `request(ctx)` function.
pub(crate) fn request_for(
    provider: &VoiceProvider,
    clip: &AudioClip,
    language: &str,
) -> Result<crate::adapter::Request, String> {
    let ctx = context(provider, clip, language);
    let engine = crate::adapter::make_engine();
    let ast = engine
        .compile(&provider.script)
        .map_err(|error| format!("Rhai compile error: {error}"))?;
    let value: Dynamic = engine
        .call_fn(&mut Scope::new(), &ast, "request", (ctx,))
        .map_err(|error| format!("request(ctx) failed: {error}"))?;
    let map = value
        .try_cast::<Map>()
        .ok_or("request(ctx) must return a map")?;
    let method = map
        .get("method")
        .and_then(|value| value.clone().into_string().ok())
        .unwrap_or_else(|| "GET".into())
        .to_uppercase();
    if method != "GET" && method != "POST" {
        return Err(format!("Unsupported method: {method}"));
    }
    let url = map
        .get("url")
        .and_then(|value| value.clone().into_string().ok())
        .ok_or("request(ctx) must return a url")?;
    crate::adapter::validate_url(&url)?;
    let mut headers = map
        .get("headers")
        .and_then(|value| value.clone().try_cast::<Map>())
        .map(|headers| {
            headers
                .into_iter()
                .filter_map(|(name, value)| {
                    value
                        .into_string()
                        .ok()
                        .map(|value| (name.to_string(), value))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let body = if let Some(multipart) = map.get("multipart") {
        let (body, content_type) = multipart_body(multipart, clip)?;
        set_header(&mut headers, "Content-Type", content_type);
        body
    } else if let Some(encoded) = map
        .get("body_base64")
        .and_then(|value| value.clone().into_string().ok())
    {
        decode_base64(&encoded)?
    } else {
        map.get("body")
            .and_then(|value| value.clone().into_string().ok())
            .unwrap_or_default()
            .into_bytes()
    };
    Ok(crate::adapter::Request {
        method,
        url,
        headers,
        body,
    })
}

/// Parses a completed response through `parse(ctx, response)`. A returned map
/// may carry `error` for providers that report failures inside a 2xx body.
pub(crate) fn parse_for(
    provider: &VoiceProvider,
    clip: &AudioClip,
    language: &str,
    status: u16,
    body: &str,
) -> Result<String, String> {
    let ctx = context(provider, clip, language);
    let mut response = Map::new();
    response.insert("status".into(), Dynamic::from(i64::from(status)));
    response.insert("body".into(), Dynamic::from(body.to_owned()));
    let engine = crate::adapter::make_engine();
    let ast = engine
        .compile(&provider.script)
        .map_err(|error| format!("Rhai compile error: {error}"))?;
    let value: Dynamic = engine
        .call_fn(&mut Scope::new(), &ast, "parse", (ctx, response))
        .map_err(|error| format!("parse(ctx, response) failed: {error}"))?;
    if let Ok(text) = value.clone().into_string() {
        return Ok(text.trim().to_owned());
    }
    let map = value
        .try_cast::<Map>()
        .ok_or("parse(ctx, response) must return a string or a map")?;
    if let Some(error) = map
        .get("error")
        .and_then(|value| value.clone().into_string().ok())
        .filter(|error| !error.trim().is_empty())
    {
        return Err(error);
    }
    let text = map
        .get("text")
        .and_then(|value| value.clone().into_string().ok())
        .unwrap_or_default();
    Ok(text.trim().to_owned())
}

/// Validates an adapter before saving: compiles it, requires both entry points,
/// and builds a request with a sample clip so structural mistakes surface
/// immediately. The sample request never performs network I/O.
pub(crate) fn validate_adapter(script: &str) -> Result<(), String> {
    crate::adapter::check_script(script, &["request", "parse"])?;
    let provider = VoiceProvider {
        id: 0,
        name: "validation".into(),
        endpoint: "https://example.test/transcribe".into(),
        api_key: String::new(),
        script: script.into(),
    };
    request_for(&provider, &test_clip(), "zh")?;
    Ok(())
}

/// User-facing failures are classified at the boundary so the UI can localize
/// them without displaying arbitrary response bodies or echoed credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TranscriptionError {
    MissingEndpoint,
    MissingKey,
    Authentication(u16),
    RateLimited,
    Http(u16),
    Network,
    AdapterRequest,
    AdapterResponse,
}

/// Only enforce a key for an unmodified built-in adapter talking to its own
/// hosted service. A local endpoint or a custom script can provide its own auth.
pub(crate) fn check_configuration(provider: &VoiceProvider) -> Result<(), TranscriptionError> {
    let expected_host = match provider.script.trim() {
        script if script == OPENAI_WHISPER.trim() => "api.openai.com",
        script if script == DEEPGRAM_LISTEN.trim() => "api.deepgram.com",
        _ => return Ok(()),
    };
    let endpoint = provider.endpoint.trim();
    if endpoint.is_empty() {
        return Err(TranscriptionError::MissingEndpoint);
    }
    if provider.api_key.trim().is_empty()
        && url::Url::parse(endpoint).is_ok_and(|url| url.host_str() == Some(expected_host))
    {
        return Err(TranscriptionError::MissingKey);
    }
    Ok(())
}

/// HTTP status is shared across transports. Only a successful response enters
/// the Rhai parser, which can still signal provider-specific business errors.
fn finish_transcription(
    provider: &VoiceProvider,
    clip: &AudioClip,
    language: &str,
    status: u16,
    body: &str,
) -> Result<String, TranscriptionError> {
    match status {
        200..=299 => parse_for(provider, clip, language, status, body)
            .map_err(|_| TranscriptionError::AdapterResponse),
        401 | 403 => Err(TranscriptionError::Authentication(status)),
        429 => Err(TranscriptionError::RateLimited),
        _ => Err(TranscriptionError::Http(status)),
    }
}

/// Starts one transcription call. The receiver yields once; the caller polls it
/// per frame so neither target blocks the UI thread.
pub(crate) fn spawn(
    ctx: &egui::Context,
    provider: VoiceProvider,
    clip: AudioClip,
    language: String,
) -> mpsc::Receiver<Result<String, TranscriptionError>> {
    let (sender, receiver) = mpsc::channel();
    if let Err(error) = check_configuration(&provider) {
        let _ = sender.send(Err(error));
        ctx.request_repaint();
        return receiver;
    }
    let egui_ctx = ctx.clone();
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::spawn(move || {
            let outcome = run_blocking(&provider, &clip, &language);
            let _ = sender.send(outcome);
            egui_ctx.request_repaint();
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async move {
            let outcome = run_web(&provider, &clip, &language).await;
            let _ = sender.send(outcome);
            egui_ctx.request_repaint();
        });
    }
    receiver
}

#[cfg(not(target_arch = "wasm32"))]
fn run_blocking(
    provider: &VoiceProvider,
    clip: &AudioClip,
    language: &str,
) -> Result<String, TranscriptionError> {
    let request =
        request_for(provider, clip, language).map_err(|_| TranscriptionError::AdapterRequest)?;
    let (status, body) = crate::adapter::send_blocking(&request, Duration::from_secs(60))
        .map_err(|_| TranscriptionError::Network)?;
    finish_transcription(provider, clip, language, status, &body)
}

#[cfg(target_arch = "wasm32")]
async fn run_web(
    provider: &VoiceProvider,
    clip: &AudioClip,
    language: &str,
) -> Result<String, TranscriptionError> {
    let request =
        request_for(provider, clip, language).map_err(|_| TranscriptionError::AdapterRequest)?;
    let (status, body) = crate::adapter::send_web(&request, Duration::from_secs(60))
        .await
        .map_err(|_| TranscriptionError::Network)?;
    finish_transcription(provider, clip, language, status, &body)
}

fn context(provider: &VoiceProvider, clip: &AudioClip, language: &str) -> Map {
    let mut ctx = Map::new();
    ctx.insert("endpoint".into(), Dynamic::from(provider.endpoint.clone()));
    ctx.insert("api_key".into(), Dynamic::from(provider.api_key.clone()));
    ctx.insert("language".into(), Dynamic::from(language.trim().to_owned()));
    ctx.insert("mime".into(), Dynamic::from(clip.mime.clone()));
    ctx.insert("format".into(), Dynamic::from(clip.format.clone()));
    ctx.insert(
        "duration_ms".into(),
        Dynamic::from(clip.duration_ms.min(i64::MAX as u64) as i64),
    );
    ctx.insert(
        "audio_base64".into(),
        Dynamic::from(encode_base64(&clip.bytes)),
    );
    ctx
}

/// Adds a header, replacing an existing case-insensitive match so an adapter
/// cannot accidentally send two Content-Type values.
fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
    headers.push((name.to_owned(), value));
}

/// Builds `multipart/form-data`. The adapter describes ordinary fields and one
/// optional file:
///
/// ```text
/// multipart: #{
///     fields: #{ model: "whisper-1" },
///     file: #{ field: "file", filename: "audio.wav" }
/// }
/// ```
///
/// Without `base64`, the recorded clip is used as the file bytes, so audio does
/// not round-trip through Rhai as a giant string. `mime` defaults to the clip's
/// MIME type; `base64` remains available for adapters that must transform audio.
fn multipart_body(descriptor: &Dynamic, clip: &AudioClip) -> Result<(Vec<u8>, String), String> {
    let map = descriptor
        .clone()
        .try_cast::<Map>()
        .ok_or("multipart must be a map")?;
    let boundary = multipart_boundary();
    let mut out = Vec::new();
    if let Some(fields) = map
        .get("fields")
        .and_then(|value| value.clone().try_cast::<Map>())
    {
        for (name, value) in fields {
            let name = escape_multipart(name.as_ref());
            let value = dynamic_field(&value)?;
            out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            out.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            );
            out.extend_from_slice(value.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
    }
    if let Some(file) = map.get("file") {
        let file = file
            .clone()
            .try_cast::<Map>()
            .ok_or("multipart.file must be a map")?;
        let field = file
            .get("field")
            .and_then(|value| value.clone().into_string().ok())
            .unwrap_or_else(|| "file".into());
        let field = escape_multipart(&field);
        let filename = file
            .get("filename")
            .and_then(|value| value.clone().into_string().ok())
            .unwrap_or_else(|| format!("audio.{}", clip.format));
        let filename = escape_multipart(&filename);
        let mime = file
            .get("mime")
            .and_then(|value| value.clone().into_string().ok())
            .unwrap_or_else(|| clip.mime.clone());
        let data = match file
            .get("base64")
            .and_then(|value| value.clone().into_string().ok())
        {
            Some(encoded) => decode_base64(&encoded)?,
            None => clip.bytes.clone(),
        };
        if data.is_empty() {
            return Err("multipart file has no audio".into());
        }
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field}\"; filename=\"{filename}\"\r\n"
            )
            .as_bytes(),
        );
        out.extend_from_slice(format!("Content-Type: {mime}\r\n\r\n").as_bytes());
        out.extend_from_slice(&data);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok((out, format!("multipart/form-data; boundary={boundary}")))
}

fn dynamic_field(value: &Dynamic) -> Result<String, String> {
    if let Ok(text) = value.clone().into_string() {
        return Ok(text);
    }
    if let Some(number) = value.clone().try_cast::<i64>() {
        return Ok(number.to_string());
    }
    if let Some(number) = value.clone().try_cast::<f64>() {
        return Ok(number.to_string());
    }
    if let Some(flag) = value.clone().try_cast::<bool>() {
        return Ok(flag.to_string());
    }
    Err("multipart field values must be strings, numbers or booleans".into())
}

/// Strips CR/LF and quotes so a provider name or filename cannot inject its own
/// multipart headers.
fn escape_multipart(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, '\r' | '\n' | '"'))
        .collect()
}

fn multipart_boundary() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let stamp = now_ms();
    let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("----ZielBoundary{stamp:x}{serial:x}")
}

/// Wall-clock milliseconds. `std::time::Instant`/`SystemTime` panic on
/// wasm32-unknown-unknown; chrono already bridges to the browser clock.
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub(crate) fn encode_base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        out.push(ALPHABET[(first >> 2) as usize] as char);
        out.push(ALPHABET[(((first & 0b11) << 4) | (second >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(((second & 0b1111) << 2) | (third >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(third & 0b11_1111) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(crate) fn decode_base64(text: &str) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Option<u8> {
        Some(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut block = [0u8; 4];
    let mut filled = 0;
    let mut padding = 0;
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            if !(2..4).contains(&filled) {
                return Err("invalid base64 padding".into());
            }
            padding += 1;
            block[filled] = 0;
            filled += 1;
        } else {
            if padding > 0 {
                return Err("invalid base64 padding".into());
            }
            block[filled] = value(byte).ok_or("invalid base64 character")?;
            filled += 1;
        }
        if filled == 4 {
            out.push((block[0] << 2) | (block[1] >> 4));
            if padding < 2 {
                out.push((block[1] << 4) | (block[2] >> 2));
            }
            if padding == 0 {
                out.push((block[2] << 6) | block[3]);
            }
            filled = 0;
            if padding > 0 {
                break;
            }
        }
    }
    if filled != 0 || padding > 2 {
        return Err("truncated base64 input".into());
    }
    Ok(out)
}

/// One microphone recording. Readiness is asynchronous on both targets: native
/// starts a child process, while wasm waits for the permission prompt. Callers
/// poll [`Self::poll_ready`] before treating the microphone as live.
pub(crate) struct Recording {
    platform: platform::Recorder,
    started_ms: i64,
    ready: Option<mpsc::Receiver<Result<(), String>>>,
}

impl Recording {
    pub(crate) fn start(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            platform: platform::start(ctx.clone(), sender),
            started_ms: now_ms(),
            ready: Some(receiver),
        }
    }

    /// `None` means the permission prompt or process start is still pending.
    pub(crate) fn poll_ready(&mut self) -> Option<Result<(), String>> {
        let ready = self.ready.as_ref()?;
        match ready.try_recv() {
            Ok(result) => {
                self.ready = None;
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.ready = None;
                Some(Err("录音器已停止".into()))
            }
        }
    }

    pub(crate) fn elapsed(&self) -> Duration {
        Duration::from_millis((now_ms() - self.started_ms).max(0) as u64)
    }

    pub(crate) fn stop(self, ctx: &egui::Context) -> mpsc::Receiver<Result<AudioClip, String>> {
        platform::stop(self.platform, self.started_ms, ctx.clone())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use std::io::Read as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    use super::*;

    const MAX_PCM_BYTES: usize = SAMPLE_RATE as usize * CHANNELS as usize * 2 * 120;

    pub(super) struct Recorder {
        child: Option<Child>,
        buffer: Arc<Mutex<Vec<u8>>>,
        reader: Option<JoinHandle<()>>,
        _tool: &'static str,
    }

    pub(super) fn start(ctx: egui::Context, ready: mpsc::Sender<Result<(), String>>) -> Recorder {
        match spawn_tool() {
            Ok((child, tool, stdout)) => {
                let buffer = Arc::new(Mutex::new(Vec::new()));
                let sink = Arc::clone(&buffer);
                let reader = std::thread::Builder::new()
                    .name("ziel-voice-capture".into())
                    .spawn(move || {
                        let mut stdout = stdout;
                        let mut chunk = [0u8; 8192];
                        loop {
                            match stdout.read(&mut chunk) {
                                Ok(0) | Err(_) => break,
                                Ok(read) => {
                                    let mut sink = sink
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                    let room = MAX_PCM_BYTES.saturating_sub(sink.len());
                                    sink.extend_from_slice(&chunk[..read.min(room)]);
                                }
                            }
                        }
                    });
                match reader {
                    Ok(reader) => {
                        let _ = ready.send(Ok(()));
                        ctx.request_repaint();
                        Recorder {
                            child: Some(child),
                            buffer,
                            reader: Some(reader),
                            _tool: tool,
                        }
                    }
                    Err(error) => {
                        let _ = ready.send(Err(format!("无法启动录音线程：{error}")));
                        ctx.request_repaint();
                        Recorder {
                            child: Some(child),
                            buffer,
                            reader: None,
                            _tool: tool,
                        }
                    }
                }
            }
            Err(error) => {
                let _ = ready.send(Err(error));
                ctx.request_repaint();
                Recorder {
                    child: None,
                    buffer: Arc::new(Mutex::new(Vec::new())),
                    reader: None,
                    _tool: "",
                }
            }
        }
    }

    type Capture = (Child, &'static str, std::process::ChildStdout);

    fn spawn_tool() -> Result<Capture, String> {
        let attempts: [(&'static str, &[&str]); 3] = [
            (
                "parec",
                &[
                    "--format=s16le",
                    "--rate=16000",
                    "--channels=1",
                    "--raw",
                    "--latency-msec=50",
                ],
            ),
            (
                "arecord",
                &["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"],
            ),
            (
                "pw-record",
                &["--format", "s16", "--rate", "16000", "--channels", "1", "-"],
            ),
        ];
        for (tool, args) in attempts {
            let child = Command::new(tool)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match child {
                Ok(mut child) => {
                    let Some(stdout) = child.stdout.take() else {
                        let _ = child.kill();
                        continue;
                    };
                    return Ok((child, tool, stdout));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("无法启动 {tool}：{error}")),
            }
        }
        Err("未找到录音工具（需要 parec、arecord 或 pw-record）".into())
    }

    pub(super) fn stop(
        mut recorder: Recorder,
        _started_ms: i64,
        ctx: egui::Context,
    ) -> mpsc::Receiver<Result<AudioClip, String>> {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            if let Some(mut child) = recorder.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(reader) = recorder.reader.take() {
                let _ = reader.join();
            }
            let samples = std::mem::take(
                &mut *recorder
                    .buffer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let outcome = AudioClip::new(
                wav_from_pcm16(&samples, SAMPLE_RATE, CHANNELS),
                "audio/wav",
                "wav",
                (samples.len() as u64 * 1000) / (u64::from(SAMPLE_RATE) * u64::from(CHANNELS) * 2),
            )
            .ok_or_else(|| "没有录到音频，请检查系统麦克风权限".to_owned());
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
        receiver
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(reader) = self.reader.take() {
                // The killed child closes stdout, so the reader exits promptly.
                let _ = reader.join();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    use super::*;

    #[derive(Default)]
    struct State {
        recorder: Option<web_sys::MediaRecorder>,
        stream: Option<web_sys::MediaStream>,
        chunks: Rc<RefCell<Vec<web_sys::Blob>>>,
        on_data: Option<Closure<dyn FnMut(web_sys::BlobEvent)>>,
        on_error: Option<Closure<dyn FnMut(web_sys::Event)>>,
        error: Rc<RefCell<Option<String>>>,
    }

    pub(super) struct Recorder {
        state: Option<Rc<RefCell<State>>>,
        cancelled: Rc<Cell<bool>>,
    }

    pub(super) fn start(ctx: egui::Context, ready: mpsc::Sender<Result<(), String>>) -> Recorder {
        let state = Rc::new(RefCell::new(State::default()));
        let cancelled = Rc::new(Cell::new(false));
        let shared = Rc::clone(&state);
        let cancel = Rc::clone(&cancelled);
        spawn_local(async move {
            let outcome = start_async(&shared, &cancel).await;
            if outcome.is_err() {
                stop_stream(&shared);
            }
            let _ = ready.send(outcome);
            ctx.request_repaint();
        });
        Recorder {
            state: Some(state),
            cancelled,
        }
    }

    async fn start_async(
        state: &Rc<RefCell<State>>,
        cancelled: &Rc<Cell<bool>>,
    ) -> Result<(), String> {
        let window = web_sys::window().ok_or("浏览器窗口不可用")?;
        let devices = window
            .navigator()
            .media_devices()
            .map_err(|_| "浏览器不支持麦克风 API".to_owned())?;
        let constraints = web_sys::MediaStreamConstraints::new();
        constraints.set_audio_bool(true);
        let promise = devices
            .get_user_media_with_constraints(&constraints)
            .map_err(|_| "无法请求麦克风权限".to_owned())?;
        let stream: web_sys::MediaStream = JsFuture::from(promise)
            .await
            .map_err(|_| "麦克风权限被拒绝或不可用".to_owned())?
            .dyn_into()
            .map_err(|_| "麦克风返回了无效的音频流".to_owned())?;
        if cancelled.get() {
            stop_tracks(&stream);
            return Err("录音已取消".into());
        }
        // Publish the stream before constructing the recorder: every later
        // error path must be able to release the microphone through
        // `stop_stream`, not just drop the JS handle.
        state.borrow_mut().stream = Some(stream.clone());
        let recorder = web_sys::MediaRecorder::new_with_media_stream(&stream)
            .map_err(|_| "无法启动浏览器录音器".to_owned())?;
        let chunks = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&chunks);
        let on_data =
            Closure::<dyn FnMut(web_sys::BlobEvent)>::new(move |event: web_sys::BlobEvent| {
                if let Some(blob) = event.data() {
                    sink.borrow_mut().push(blob);
                }
            });
        recorder.set_ondataavailable(Some(on_data.as_ref().unchecked_ref()));
        let error = Rc::new(RefCell::new(None));
        let error_slot = Rc::clone(&error);
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event| {
            *error_slot.borrow_mut() = Some("浏览器录音器报告错误".into());
        });
        recorder.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        recorder
            .start()
            .map_err(|_| "无法开始浏览器录音".to_owned())?;
        let mut slot = state.borrow_mut();
        slot.recorder = Some(recorder);
        slot.stream = Some(stream);
        slot.chunks = chunks;
        slot.on_data = Some(on_data);
        slot.on_error = Some(on_error);
        slot.error = error;
        Ok(())
    }

    pub(super) fn stop(
        mut recorder: Recorder,
        started_ms: i64,
        ctx: egui::Context,
    ) -> mpsc::Receiver<Result<AudioClip, String>> {
        let (sender, receiver) = mpsc::channel();
        recorder.cancelled.set(true);
        let state = recorder
            .state
            .take()
            .unwrap_or_else(|| Rc::new(RefCell::new(State::default())));
        spawn_local(async move {
            let outcome = stop_async(&state, started_ms).await;
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
        receiver
    }

    async fn stop_async(state: &Rc<RefCell<State>>, started_ms: i64) -> Result<AudioClip, String> {
        let (recorder, stream, chunks, error) = {
            let mut slot = state.borrow_mut();
            (
                slot.recorder.take(),
                slot.stream.take(),
                Rc::clone(&slot.chunks),
                Rc::clone(&slot.error),
            )
        };
        let recorder = recorder.ok_or("录音器尚未开始")?;
        let stopped = js_sys::Promise::new(&mut |resolve, _reject| {
            let resolve = resolve.clone();
            let callback = Closure::once_into_js(move |_event: web_sys::Event| {
                let _ = resolve.call0(&JsValue::UNDEFINED);
            });
            recorder.set_onstop(Some(callback.unchecked_ref()));
        });
        if recorder.stop().is_err() {
            if let Some(stream) = &stream {
                stop_tracks(stream);
            }
            return Err("无法停止浏览器录音".into());
        }
        let _ = JsFuture::from(stopped).await;
        if let Some(stream) = &stream {
            stop_tracks(stream);
        }
        if let Some(message) = error.borrow_mut().take() {
            return Err(message);
        }
        let parts = js_sys::Array::new();
        for blob in chunks.borrow().iter() {
            parts.push(blob.as_ref());
        }
        if parts.length() == 0 {
            return Err("没有录到音频".into());
        }
        let blob: web_sys::Blob = web_sys::Blob::new_with_blob_sequence(&parts.into())
            .map_err(|_| "无法合并录音数据".to_owned())?;
        let mime = {
            let mime = recorder.mime_type();
            if mime.is_empty() {
                "audio/webm".to_owned()
            } else {
                mime
            }
        };
        let buffer = JsFuture::from(blob.array_buffer())
            .await
            .map_err(|_| "无法读取录音数据".to_owned())?;
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        let format = match mime.as_str() {
            mime if mime.contains("ogg") => "ogg",
            mime if mime.contains("mp4") => "m4a",
            mime if mime.contains("wav") => "wav",
            _ => "webm",
        };
        AudioClip::new(bytes, &mime, format, (now_ms() - started_ms).max(0) as u64)
            .ok_or_else(|| "没有录到音频".into())
    }

    fn stop_stream(state: &Rc<RefCell<State>>) {
        let stream = state.borrow_mut().stream.take();
        if let Some(stream) = stream {
            stop_tracks(&stream);
        }
        if let Some(recorder) = state.borrow().recorder.as_ref() {
            let _ = recorder.stop();
        }
    }

    fn stop_tracks(stream: &web_sys::MediaStream) {
        let tracks = stream.get_tracks();
        for index in 0..tracks.length() {
            if let Ok(track) = tracks.get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                track.stop();
            }
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            self.cancelled.set(true);
            if let Some(state) = self.state.take() {
                stop_stream(&state);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(script: &str) -> VoiceProvider {
        VoiceProvider {
            id: 1,
            name: "test".into(),
            endpoint: "https://example.test/transcribe".into(),
            api_key: "secret".into(),
            script: script.into(),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn local_or_custom_speech_adapter_can_run_without_a_key() {
        let mut provider = default_voice_providers().remove(0);
        assert_eq!(
            check_configuration(&provider),
            Err(TranscriptionError::MissingKey)
        );
        provider.endpoint.clear();
        assert_eq!(
            check_configuration(&provider),
            Err(TranscriptionError::MissingEndpoint)
        );
        provider.endpoint = "http://localhost:8080/transcribe".into();
        assert_eq!(check_configuration(&provider), Ok(()));
        provider.endpoint = "https://api.openai.com/v1/audio/transcriptions".into();
        provider.script.push_str("\n// Custom authentication");
        assert_eq!(check_configuration(&provider), Ok(()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn speech_http_failures_preserve_status_without_exposing_raw_bodies() {
        let provider = provider(OPENAI_WHISPER);
        let clip = test_clip();
        for (status, error) in [
            (401, TranscriptionError::Authentication(401)),
            (403, TranscriptionError::Authentication(403)),
            (429, TranscriptionError::RateLimited),
            (500, TranscriptionError::Http(500)),
        ] {
            assert_eq!(
                finish_transcription(&provider, &clip, "zh", status, "provider debug details"),
                Err(error)
            );
        }
        assert_eq!(
            finish_transcription(&provider, &clip, "zh", 200, r#"{"text":"你好"}"#),
            Ok("你好".into())
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn openai_adapter_builds_multipart_and_parses_text() {
        let clip = test_clip();
        let provider = provider(OPENAI_WHISPER);
        let request = request_for(&provider, &clip, "zh").expect("request");
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, provider.endpoint);
        let content_type = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.as_str())
            .expect("multipart content type");
        assert!(content_type.starts_with("multipart/form-data; boundary="));
        let body = String::from_utf8_lossy(&request.body);
        assert!(body.contains("name=\"model\""));
        assert!(body.contains("whisper-1"));
        assert!(body.contains("name=\"file\"; filename=\"audio.wav\""));
        assert!(body.contains("RIFF"));
        let text =
            parse_for(&provider, &clip, "zh", 200, r#"{"text":" 你好世界 "}"#).expect("parse");
        assert_eq!(text, "你好世界");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn deepgram_adapter_sends_raw_audio_and_reads_the_transcript() {
        let clip = test_clip();
        let provider = provider(DEEPGRAM_LISTEN);
        let request = request_for(&provider, &clip, "en").expect("request");
        assert_eq!(request.method, "POST");
        assert!(request.url.starts_with(&format!("{}?", provider.endpoint)));
        assert!(request.url.contains("language=en"));
        assert_eq!(request.body, clip.bytes);
        let body = r#"{"results":{"channels":[{"alternatives":[{"transcript":"hello"}]}]}}"#;
        let text = parse_for(&provider, &clip, "en", 200, body).expect("parse");
        assert_eq!(text, "hello");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn adapters_must_define_both_functions_and_use_https() {
        assert!(validate_adapter(OPENAI_WHISPER).is_ok());
        assert!(validate_adapter(DEEPGRAM_LISTEN).is_ok());
        assert!(validate_adapter("fn request(ctx) {").is_err());
        assert!(
            validate_adapter(
                "fn request(ctx) { #{ method: \"GET\", url: \"http://example.test\" } }"
            )
            .is_err()
        );
        assert!(
            validate_adapter(
                "fn request(ctx) { #{ method: \"POST\", url: \"https://example.test\", body: \"x\" } }"
            )
            .is_err(),
            "a missing parse function must be rejected"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn base64_roundtrips_known_vectors() {
        for (raw, encoded) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode_base64(raw), encoded);
            assert_eq!(decode_base64(encoded).unwrap(), raw);
        }
        assert!(decode_base64("Zm9v!").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wav_header_describes_pcm16_mono() {
        let pcm = [0u8, 1, 2, 3];
        let wav = wav_from_pcm16(&pcm, 16_000, 1);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[44..], &pcm);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn configured_key_wins_and_defaults_are_valid() {
        let mut providers = default_voice_providers();
        assert_eq!(active_provider(&providers).unwrap().id, 1);
        providers[1].api_key = "deepgram-key".into();
        assert_eq!(active_provider(&providers).unwrap().id, 2);
        providers[0].api_key = "openai-key".into();
        assert_eq!(active_provider(&providers).unwrap().id, 1);
        for provider in &providers {
            assert!(validate_adapter(&provider.script).is_ok());
        }
        let mut ids: Vec<u64> = providers.iter().map(|provider| provider.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), providers.len());
    }
}
