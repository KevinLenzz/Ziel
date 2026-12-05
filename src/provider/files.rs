//! Provider-native document parsing.
//!
//! A model provider may parse documents itself, which preserves layout that a
//! local extractor loses. DeepSeek exposes a Files API: upload a document with
//! `purpose=rich_layout_recognition`, then send a `file` content part carrying
//! the returned `file_id`. OpenAI-compatible endpoints that accept PDFs can
//! receive the bytes inline through rig. Local extraction, page rendering and
//! custom Rhai parsers are fallbacks for providers that reject or lack this
//! path.
//!
//! Uploads are bounded to one hour on DeepSeek and never persisted by Ziel;
//! the returned id is used for the current request only.

use serde::Deserialize;
use std::time::Duration;

use crate::documents::DocumentFormat;

/// DeepSeek deletes the uploaded copy after this many seconds. The id is only
/// needed for the current request.
pub(crate) const UPLOAD_LIFETIME_SECONDS: u32 = 3600;
const UPLOAD_PURPOSE: &str = "rich_layout_recognition";
const BOUNDARY: &str = "----ZielDocumentBoundary7MA4YWxkTrZu0gW";
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// How a provider accepts original document bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeFiles {
    /// DeepSeek Files API: upload every supported document, then send its id.
    DeepSeek,
    /// Inline PDF document part; other document formats still need a fallback.
    PdfInline,
    /// No known provider-native document path.
    Unsupported,
}

impl NativeFiles {
    pub(crate) fn supports(self, format: DocumentFormat) -> bool {
        match self {
            Self::DeepSeek => matches!(
                format,
                DocumentFormat::Pdf
                    | DocumentFormat::Docx
                    | DocumentFormat::Pptx
                    | DocumentFormat::Doc
                    | DocumentFormat::Ppt
            ),
            Self::PdfInline => format == DocumentFormat::Pdf,
            Self::Unsupported => false,
        }
    }
}

/// Selects the provider-native route from the configured base URL. Unknown
/// OpenAI-compatible gateways stay on the local path because they may silently
/// drop a document part; known file-capable hosts are listed explicitly.
pub(crate) fn route(base_url: &str) -> NativeFiles {
    let Some(host) = url::Url::parse(base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
    else {
        return NativeFiles::Unsupported;
    };
    if host == "api.deepseek.com" || host.ends_with(".deepseek.com") {
        NativeFiles::DeepSeek
    } else if host == "api.openai.com"
        || host.ends_with(".openai.azure.com")
        || host == "openrouter.ai"
        || host == "api.mistral.ai"
    {
        NativeFiles::PdfInline
    } else {
        NativeFiles::Unsupported
    }
}

/// Uploads one document to DeepSeek's Files API and returns its `file_id`.
/// The body is assembled on both targets; only the HTTP transport differs.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn upload_blocking(
    base_url: &str,
    api_key: &str,
    name: &str,
    format: DocumentFormat,
    bytes: &[u8],
) -> Result<String, String> {
    let request = upload_request(base_url, api_key, name, format, bytes)?;
    let (_, body) = crate::adapter::send_blocking(&request, UPLOAD_TIMEOUT)?;
    parse_file_id(&body)
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn upload_web(
    base_url: &str,
    api_key: &str,
    name: &str,
    format: DocumentFormat,
    bytes: &[u8],
) -> Result<String, String> {
    let request = upload_request(base_url, api_key, name, format, bytes)?;
    let (_, body) = crate::adapter::send_web(&request, UPLOAD_TIMEOUT).await?;
    parse_file_id(&body)
}

fn upload_request(
    base_url: &str,
    api_key: &str,
    name: &str,
    format: DocumentFormat,
    bytes: &[u8],
) -> Result<crate::adapter::Request, String> {
    if api_key.trim().is_empty() {
        return Err("DeepSeek API 密钥为空，无法使用供应商文件解析".into());
    }
    let url = files_url(base_url)?;
    crate::adapter::validate_url(&url)?;
    Ok(crate::adapter::Request {
        method: "POST".into(),
        url,
        headers: vec![
            ("Authorization".into(), format!("Bearer {api_key}")),
            (
                "Content-Type".into(),
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ),
        ],
        body: multipart_body(name, format, bytes),
    })
}

/// DeepSeek's upload route is rooted at the API origin. The configured base may
/// end in `/v1`, `/beta` or a trailing slash.
fn files_url(base_url: &str) -> Result<String, String> {
    let mut url = url::Url::parse(base_url).map_err(|error| format!("无效的 API 地址：{error}"))?;
    url.set_path("/files");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.into())
}

fn multipart_body(name: &str, format: DocumentFormat, bytes: &[u8]) -> Vec<u8> {
    let filename = safe_filename(name);
    let mut out = Vec::with_capacity(bytes.len() + 512);
    let field = |out: &mut Vec<u8>, name: &str, value: &str| {
        out.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        out.extend_from_slice(value.as_bytes());
        out.extend_from_slice(b"\r\n");
    };
    // DeepSeek requires `purpose` to precede the file field.
    field(&mut out, "purpose", UPLOAD_PURPOSE);
    field(&mut out, "expires_after[anchor]", "created_at");
    field(
        &mut out,
        "expires_after[seconds]",
        &UPLOAD_LIFETIME_SECONDS.to_string(),
    );
    out.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
    out.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n")
            .as_bytes(),
    );
    out.extend_from_slice(format!("Content-Type: {}\r\n\r\n", format.mime()).as_bytes());
    out.extend_from_slice(bytes);
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    out
}

/// Keeps the server-visible filename to one path-free, quoted string. The
/// extension is preserved because DeepSeek detects the parser from it.
fn safe_filename(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("document").trim();
    let cleaned: String = name
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '"')
        .take(120)
        .collect();
    if cleaned.is_empty() {
        "document".into()
    } else {
        cleaned
    }
}

#[derive(Deserialize)]
struct UploadReply {
    id: String,
}

fn parse_file_id(body: &str) -> Result<String, String> {
    let reply: UploadReply =
        serde_json::from_str(body).map_err(|error| format!("文件上传响应无效：{error}"))?;
    if reply.id.trim().is_empty() {
        return Err("文件上传响应没有 file_id".into());
    }
    Ok(reply.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn routes_only_known_file_capable_hosts() {
        assert_eq!(route("https://api.deepseek.com/v1"), NativeFiles::DeepSeek);
        assert_eq!(route("https://api.openai.com/v1"), NativeFiles::PdfInline);
        assert_eq!(
            route("https://example.invalid/v1"),
            NativeFiles::Unsupported
        );
        assert!(NativeFiles::DeepSeek.supports(DocumentFormat::Docx));
        assert!(!NativeFiles::PdfInline.supports(DocumentFormat::Docx));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn multipart_puts_purpose_before_the_file_and_keeps_the_name() {
        let body = multipart_body("../扫描\\图纸.PDF", DocumentFormat::Pdf, b"PDFDATA");
        let text = String::from_utf8_lossy(&body);
        let purpose = text.find("name=\"purpose\"").expect("purpose field");
        let file = text.find("name=\"file\"").expect("file field");
        assert!(purpose < file, "purpose must precede the file field");
        assert!(text.contains(UPLOAD_PURPOSE));
        assert!(text.contains("expires_after[seconds]"));
        assert!(text.contains("filename=\"图纸.PDF\""));
        assert!(text.contains("Content-Type: application/pdf"));
        assert!(body.windows(7).any(|window| window == b"PDFDATA"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn upload_reply_requires_a_non_empty_id() {
        assert_eq!(
            parse_file_id(r#"{"id":"file-api-123"}"#).unwrap(),
            "file-api-123"
        );
        assert!(parse_file_id("not json").is_err());
        assert!(parse_file_id(r#"{"id":""}"#).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn files_url_uses_the_api_origin() {
        assert_eq!(
            files_url("https://api.deepseek.com/v1").unwrap(),
            "https://api.deepseek.com/files"
        );
        assert_eq!(
            files_url("https://api.deepseek.com/beta/").unwrap(),
            "https://api.deepseek.com/files"
        );
    }
}
