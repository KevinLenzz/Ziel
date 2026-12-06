//! Image content detection and OpenAI-compatible vision providers.
//!
//! The primary path sends the image directly to the selected chat model through
//! rig's multimodal message. When that model rejects image input (or a known
//! capability says it cannot see), the runtime asks the active provider here to
//! transcribe the image and retries with text only.
//!
//! Providers use the same Rhai request/parse contract as web and speech
//! adapters. The built-in script targets any OpenAI-compatible
//! `/chat/completions` endpoint; `endpoint`, `api_key` and `model` are the three
//! fields the user edits in 「更多 → 图片」.

use rhai::{Dynamic, Map, Scope};
use serde::{Deserialize, Serialize};

pub(crate) const OPENAI_VISION: &str = include_str!("../../assets/scripts/openai_vision.rhai");
pub(crate) const ADAPTER_GUIDE: &str =
    include_str!("../../assets/scripts/vision-adapters-guide.md");
pub(crate) const MAX_TRANSCRIPT_BYTES: usize = 32 * 1024;

/// Image formats every image-taking provider accepts. HEIC/HEIF are included
/// because rig advertises them, but a provider may still reject them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageMedia {
    Png,
    Jpeg,
    Gif,
    Webp,
    Heic,
}

impl ImageMedia {
    pub(crate) fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
            return Some(Self::Png);
        }
        if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
            let brand = &bytes[8..12];
            if matches!(
                brand,
                b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"heif" | b"heis"
            ) {
                return Some(Self::Heic);
            }
        }
        None
    }

    pub(crate) fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Heic => "image/heic",
        }
    }
}

/// One image ready for the vision provider. Base64 is produced once per send so
/// a primary-model retry does not re-encode the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImageInput {
    pub name: String,
    pub media: ImageMedia,
    pub base64: String,
}

impl ImageInput {
    pub(crate) fn new(name: impl Into<String>, media: ImageMedia, bytes: &[u8]) -> Self {
        use base64::Engine as _;
        Self {
            name: name.into(),
            media,
            base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }
}

/// One configured image-recognition provider.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct ImageProvider {
    pub id: u64,
    pub name: String,
    /// API base, for example `https://api.openai.com/v1`.
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
    pub script: String,
}

impl std::fmt::Debug for ImageProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ImageProvider")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("endpoint", &self.endpoint)
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("script", &self.script)
            .finish()
    }
}

impl ImageProvider {
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            name: "OpenAI-compatible Vision".into(),
            endpoint: "https://api.openai.com/v1".into(),
            api_key: String::new(),
            model: "gpt-4o-mini".into(),
            script: OPENAI_VISION.into(),
        }
    }
}

pub(crate) fn default_image_providers() -> Vec<ImageProvider> {
    vec![ImageProvider::new(1)]
}

pub(crate) fn active_image_provider(
    providers: &[ImageProvider],
    active: Option<u64>,
) -> Option<&ImageProvider> {
    active
        .and_then(|id| providers.iter().find(|provider| provider.id == id))
        .or_else(|| {
            providers
                .iter()
                .find(|provider| !provider.api_key.trim().is_empty())
        })
        .or_else(|| providers.first())
}

fn context(provider: &ImageProvider, image: &ImageInput, question: &str) -> Map {
    let mut ctx = Map::new();
    ctx.insert("file_name".into(), Dynamic::from(image.name.clone()));
    ctx.insert("mime".into(), Dynamic::from(image.media.mime().to_owned()));
    ctx.insert("image_base64".into(), Dynamic::from(image.base64.clone()));
    ctx.insert("question".into(), Dynamic::from(question.trim().to_owned()));
    ctx.insert(
        "endpoint".into(),
        Dynamic::from(provider.endpoint.trim().trim_end_matches('/').to_owned()),
    );
    ctx.insert("api_key".into(), Dynamic::from(provider.api_key.clone()));
    ctx.insert("model".into(), Dynamic::from(provider.model.clone()));
    ctx
}

pub(crate) struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub(crate) fn request_for(
    provider: &ImageProvider,
    image: &ImageInput,
    question: &str,
) -> Result<Request, String> {
    let ctx = context(provider, image, question);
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
    let headers = map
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
                .collect()
        })
        .unwrap_or_default();
    let body = map
        .get("body")
        .and_then(|value| value.clone().into_string().ok());
    Ok(Request {
        method,
        url,
        headers,
        body: body.unwrap_or_default().into_bytes(),
    })
}

pub(crate) fn parse_for(
    provider: &ImageProvider,
    image: &ImageInput,
    question: &str,
    status: u16,
    body: &str,
) -> Result<String, String> {
    let ctx = context(provider, image, question);
    let engine = crate::adapter::make_engine();
    let ast = engine
        .compile(&provider.script)
        .map_err(|error| format!("Rhai compile error: {error}"))?;
    let response: Map = {
        let mut map = Map::new();
        map.insert("status".into(), Dynamic::from(i64::from(status)));
        map.insert("body".into(), Dynamic::from(body.to_owned()));
        map
    };
    let value: Dynamic = engine
        .call_fn(&mut Scope::new(), &ast, "parse", (ctx, response))
        .map_err(|error| format!("parse(ctx, response) failed: {error}"))?;
    let text = if let Ok(text) = value.clone().into_string() {
        text
    } else if let Some(map) = value.try_cast::<Map>() {
        map.get("text")
            .and_then(|value| value.clone().into_string().ok())
            .ok_or("parse(...) map must contain a string field `text`")?
    } else {
        return Err("parse(...) must return a string or #{ text: \"...\" }".into());
    };
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("图片识别提供方返回了空文本".into());
    }
    Ok(text.chars().take(MAX_TRANSCRIPT_BYTES).collect::<String>())
}

/// Validates the script and its OpenAI-compatible request shape.
pub(crate) fn validate_adapter(script: &str) -> Result<(), String> {
    crate::adapter::check_script(script, &["request", "parse"])?;
    let provider = ImageProvider {
        id: 0,
        name: "validation".into(),
        endpoint: "https://example.test/v1".into(),
        api_key: "test".into(),
        model: "test".into(),
        script: script.into(),
    };
    let image = ImageInput {
        name: "sample.png".into(),
        media: ImageMedia::Png,
        base64: String::new(),
    };
    let request = request_for(&provider, &image, "描述图片")?;
    if request.method != "POST" {
        return Err("vision adapter must build a POST request".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_blocking(
    provider: &ImageProvider,
    image: &ImageInput,
    question: &str,
) -> Result<String, String> {
    let request = request_for(provider, image, question)?;
    let http = crate::adapter::Request {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body: request.body,
    };
    let (status, body) = crate::adapter::send_blocking(&http, std::time::Duration::from_secs(60))?;
    parse_for(provider, image, question, status, &body)
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn run_web(
    provider: &ImageProvider,
    image: &ImageInput,
    question: &str,
) -> Result<String, String> {
    let request = request_for(provider, image, question)?;
    let http = crate::adapter::Request {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body: request.body,
    };
    let (status, body) =
        crate::adapter::send_web(&http, std::time::Duration::from_secs(60)).await?;
    parse_for(provider, image, question, status, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sniffs_supported_image_formats() {
        assert_eq!(
            ImageMedia::sniff(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
            Some(ImageMedia::Png)
        );
        assert_eq!(
            ImageMedia::sniff(&[0xff, 0xd8, 0xff, 0]),
            Some(ImageMedia::Jpeg)
        );
        assert_eq!(ImageMedia::sniff(b"GIF89a...."), Some(ImageMedia::Gif));
        assert_eq!(
            ImageMedia::sniff(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Some(ImageMedia::Webp)
        );
        assert_eq!(ImageMedia::sniff(b"plain text"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn built_in_adapter_builds_an_openai_vision_request() {
        let provider = ImageProvider {
            id: 1,
            name: "test".into(),
            endpoint: "https://example.test/v1/".into(),
            api_key: "secret".into(),
            model: "vision-model".into(),
            script: OPENAI_VISION.into(),
        };
        let image = ImageInput {
            name: "picture.png".into(),
            media: ImageMedia::Png,
            base64: "AAAA".into(),
        };
        let request = request_for(&provider, &image, "描述图片").unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://example.test/v1/chat/completions");
        assert!(
            request
                .headers
                .iter()
                .any(|(name, value)| name == "Authorization" && value == "Bearer secret")
        );
        let body = String::from_utf8(request.body).unwrap();
        assert!(body.contains("data:image/png;base64,AAAA"));
        assert!(body.contains("vision-model"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn parse_accepts_map_or_string_and_trims() {
        let provider = ImageProvider {
            id: 1,
            name: "test".into(),
            endpoint: "https://example.test/v1".into(),
            api_key: String::new(),
            model: String::new(),
            script: r#"
                fn request(ctx) { #{ method: "POST", url: "https://example.test/v1", headers: #{}, body: () } }
                fn parse(ctx, response) {
                    if ctx.image_base64 == "map" { #{ text: "  map text  " } } else { "  string text  " }
                }
            "#
            .into(),
        };
        let image = ImageInput {
            name: "a.png".into(),
            media: ImageMedia::Png,
            base64: "map".into(),
        };
        assert_eq!(
            parse_for(&provider, &image, "", 200, "{}").unwrap(),
            "map text"
        );
        let image = ImageInput {
            base64: "string".into(),
            ..image
        };
        assert_eq!(
            parse_for(&provider, &image, "", 200, "{}").unwrap(),
            "string text"
        );
    }
}
