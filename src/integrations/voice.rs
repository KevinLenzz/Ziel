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

pub(crate) const OPENAI_WHISPER: &str = include_str!("../../assets/scripts/openai_whisper.rhai");
pub(crate) const DEEPGRAM_LISTEN: &str = include_str!("../../assets/scripts/deepgram_listen.rhai");
pub(crate) const VOICE_GUIDE: &str = include_str!("../../assets/scripts/voice-adapters-guide.md");

/// One configured speech-to-text provider. The script is stored verbatim in the
/// book so edits survive restarts and the same adapter opens in the editor.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct VoiceProvider {
    pub id: u64,
    pub name: String,
    pub endpoint: String,
    pub api_key: String,
    pub script: String,
}

impl std::fmt::Debug for VoiceProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VoiceProvider")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("endpoint", &self.endpoint)
            .field("api_key", &"<redacted>")
            .field("script", &self.script)
            .finish()
    }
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

/// Wall-clock milliseconds. `std::time::Instant`/`SystemTime` panic on
/// wasm32-unknown-unknown; chrono already bridges to the browser clock.
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

mod adapter;
mod recording;
#[cfg(test)]
mod tests;

pub(crate) use adapter::{check_configuration, spawn, test_clip, validate_adapter};
pub(crate) use recording::Recording;
