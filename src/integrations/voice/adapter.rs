use super::*;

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
pub(crate) fn finish_transcription(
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
