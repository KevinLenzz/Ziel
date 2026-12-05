use super::adapter::{
    decode_base64, encode_base64, finish_transcription, parse_for, request_for, test_clip,
    wav_from_pcm16,
};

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
    let text = parse_for(&provider, &clip, "zh", 200, r#"{"text":" 你好世界 "}"#).expect("parse");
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
        validate_adapter("fn request(ctx) { #{ method: \"GET\", url: \"http://example.test\" } }")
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
