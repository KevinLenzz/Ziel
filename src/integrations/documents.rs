//! Local document extraction plus user-editable Rhai parsing providers.
//!
//! The attachment pipeline first classifies a file (see [`crate::attachments`]).
//! Text files never reach this module. PDF, DOCX and PPTX are extracted locally
//! so a normal conversation does not need an extra network round-trip. Legacy
//! `.doc`/`.ppt` files have no reliable pure-Rust parser, so they get a
//! best-effort text scan of their OLE streams and can be routed to a user script.
//!
//! Custom providers mirror the web-search adapters:
//!
//! ```text
//! request(ctx) -> #{ method, url, headers, body }
//! parse(ctx, #{ status, body }) -> "text" | #{ text: "..." }
//! ```
//!
//! `ctx` carries `file_name`, `mime`, `format`, `size`, `data_base64`,
//! `local_text`, `endpoint`, `api_key` and `model`. Rust performs the network
//! request on both targets; scripts stay synchronous and cheap. On wasm the
//! shared engine also exposes `eval_js(url, input)` for online parser scripts;
//! native builds deliberately contain no JS engine and return a clear error.

use std::io::{Cursor, Read};

use rhai::{Dynamic, Map, Scope};
use serde::{Deserialize, Serialize};

use crate::attachments::Attachment;

pub(crate) const CUSTOM_DOC_PARSER: &str =
    include_str!("../../assets/scripts/custom_doc_parser.rhai");
pub(crate) const ADAPTER_GUIDE: &str = include_str!("../../assets/scripts/doc-adapters-guide.md");
pub(crate) const MAX_EXTRACTED_BYTES: usize = 512 * 1024;
/// A scanned PDF can have hundreds of pages. Cap the vision work per file;
/// the runtime reports the truncation in a notice.
pub(crate) const MAX_PDF_RENDER_PAGES: usize = 8;
/// Raw PNG budget for one PDF. Base64 adds about a third, so keep this below
/// the provider request limit.
pub(crate) const MAX_PDF_RENDER_BYTES: usize = 6 * 1024 * 1024;
/// Longest rendered page side in pixels. This keeps scanned text readable
/// without producing multi-megabyte pages.
const PDF_MAX_DIMENSION: f32 = 1600.0;

/// A document format the attachment pipeline knows about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocumentFormat {
    Pdf,
    Docx,
    Pptx,
    Doc,
    Ppt,
    /// A file without a built-in classifier; only a custom provider handles it.
    Unknown,
}

impl DocumentFormat {
    pub(crate) fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            "pptx" => Some(Self::Pptx),
            "doc" => Some(Self::Doc),
            "ppt" => Some(Self::Ppt),
            _ => None,
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Doc => "doc",
            Self::Ppt => "ppt",
            Self::Unknown => "bin",
        }
    }

    pub(crate) fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Self::Doc => "application/msword",
            Self::Ppt => "application/vnd.ms-powerpoint",
            Self::Unknown => "application/octet-stream",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Docx => "DOCX",
            Self::Pptx => "PPTX",
            Self::Doc => "DOC",
            Self::Ppt => "PPT",
            Self::Unknown => "文件",
        }
    }
}

/// Result of reading a document without a provider. `text` is always capped to
/// [`MAX_EXTRACTED_BYTES`]; `best_effort` marks the heuristic OLE scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocalExtraction {
    pub text: String,
    pub best_effort: bool,
    pub error: Option<String>,
}

/// Extracts text from a supported local format. An empty result or an error is
/// not fatal: the caller keeps the raw bytes for the provider fallback and
/// records the reason as a notice.
pub(crate) fn extract_local(
    format: DocumentFormat,
    bytes: &[u8],
    budget: usize,
) -> LocalExtraction {
    let budget = budget.min(MAX_EXTRACTED_BYTES);
    let outcome = match format {
        DocumentFormat::Pdf => extract_pdf(bytes),
        DocumentFormat::Docx => extract_docx(bytes),
        DocumentFormat::Pptx => extract_pptx(bytes),
        DocumentFormat::Doc | DocumentFormat::Ppt => extract_legacy(bytes, format),
        DocumentFormat::Unknown => Err("没有内置解析器".into()),
    };
    match outcome {
        Ok((text, best_effort)) => {
            let text = clean_text(&text, budget);
            if text.trim().is_empty() {
                LocalExtraction {
                    text,
                    best_effort,
                    error: Some("没有抽取到可读文本（可能是扫描件或加密文件）".into()),
                }
            } else {
                LocalExtraction {
                    text,
                    best_effort,
                    error: None,
                }
            }
        }
        Err(error) => LocalExtraction {
            text: String::new(),
            best_effort: false,
            error: Some(error),
        },
    }
}

fn extract_pdf(bytes: &[u8]) -> Result<(String, bool), String> {
    pdf_extract::extract_text_from_mem(bytes)
        .map(|text| (text, false))
        .map_err(|error| format!("PDF 本地抽取失败：{error}"))
}

/// Page images rendered from a PDF that had no extractable text layer.
#[derive(Clone, Debug)]
pub(crate) struct RenderedPdf {
    pub images: Vec<crate::vision::ImageInput>,
    pub total_pages: usize,
    /// At least one page was skipped because of the page/byte budget.
    pub truncated: bool,
}

/// Rasterizes PDF pages with the pure-Rust hayro renderer. This is only used
/// when local text extraction produced nothing, so scanned pages and outlined
/// text can still be read by the vision model. Rendering is bounded by page
/// count, output size and a maximum edge length; at least one page must succeed.
pub(crate) fn render_pdf_pages(name: &str, bytes: &[u8]) -> Result<RenderedPdf, String> {
    let pdf = hayro::hayro_syntax::Pdf::new(bytes.to_vec())
        .map_err(|error| format!("PDF 页面渲染失败：{error:?}"))?;
    let total_pages = pdf.pages().len();
    if total_pages == 0 {
        return Err("PDF 没有页面".into());
    }
    let cache = hayro::RenderCache::new();
    let settings = hayro::hayro_interpret::InterpreterSettings::default();
    let render_settings = hayro::RenderSettings::default();
    let mut images = Vec::new();
    let mut used = 0usize;
    let mut truncated = false;
    for (index, page) in pdf.pages().iter().enumerate() {
        if index >= MAX_PDF_RENDER_PAGES {
            truncated = true;
            break;
        }
        let (width, height) = page.render_dimensions();
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            continue;
        }
        let scale = (PDF_MAX_DIMENSION / width.max(height)).clamp(0.5, 2.0);
        let pixmap = hayro::render(
            page,
            &cache,
            &settings,
            &render_settings,
            &hayro::PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let png = pixmap
            .into_png()
            .map_err(|error| format!("PDF 页面编码失败：{error:?}"))?;
        if !images.is_empty() && used.saturating_add(png.len()) > MAX_PDF_RENDER_BYTES {
            truncated = true;
            break;
        }
        used = used.saturating_add(png.len());
        images.push(crate::vision::ImageInput::new(
            format!("{name} 第 {} 页", index + 1),
            crate::vision::ImageMedia::Png,
            &png,
        ));
    }
    if images.is_empty() {
        return Err("PDF 页面没有可渲染内容".into());
    }
    truncated |= images.len() < total_pages;
    Ok(RenderedPdf {
        images,
        total_pages,
        truncated,
    })
}

fn extract_docx(bytes: &[u8]) -> Result<(String, bool), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("DOCX 不是有效的 ZIP：{error}"))?;
    let xml = read_zip_entry(&mut archive, "word/document.xml")?;
    let mut out = String::new();
    for node in roxmltree::Document::parse(&xml)
        .map_err(|error| format!("DOCX XML 解析失败：{error}"))?
        .descendants()
    {
        if !node.is_element() {
            continue;
        }
        match node.tag_name().name() {
            "t" => {
                if let Some(text) = node.text() {
                    out.push_str(text);
                }
            }
            "tab" => out.push('\t'),
            "br" => out.push('\n'),
            "p" => out.push('\n'),
            _ => {}
        }
    }
    Ok((out, false))
}

fn extract_pptx(bytes: &[u8]) -> Result<(String, bool), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("PPTX 不是有效的 ZIP：{error}"))?;
    let mut slides: Vec<(u32, String)> = Vec::new();
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|entry| entry.ok().map(|name| name.into_owned()))
        .collect();
    for entry in names {
        let Some(number) = slide_number(&entry) else {
            continue;
        };
        let xml = read_zip_entry(&mut archive, &entry)?;
        let mut out = String::new();
        for node in roxmltree::Document::parse(&xml)
            .map_err(|error| format!("PPTX XML 解析失败：{error}"))?
            .descendants()
        {
            if node.is_element()
                && node.tag_name().name() == "t"
                && let Some(text) = node.text()
            {
                out.push_str(text);
            }
        }
        if !out.trim().is_empty() {
            slides.push((number, out));
        }
    }
    slides.sort_by_key(|(number, _)| *number);
    let mut out = String::new();
    for (index, (_, text)) in slides.into_iter().enumerate() {
        if index > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&format!("第 {} 页\n", index + 1));
        out.push_str(&text);
    }
    Ok((out, false))
}

fn slide_number(path: &str) -> Option<u32> {
    let name = path
        .strip_prefix("ppt/slides/slide")?
        .strip_suffix(".xml")?;
    name.parse().ok()
}

fn read_zip_entry(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<String, String> {
    let mut file = archive
        .by_name(name)
        .map_err(|error| format!("缺少 {name}：{error}"))?;
    let mut xml = String::new();
    file.read_to_string(&mut xml)
        .map_err(|error| format!("读取 {name} 失败：{error}"))?;
    Ok(xml)
}

fn extract_legacy(bytes: &[u8], format: DocumentFormat) -> Result<(String, bool), String> {
    let cursor = Cursor::new(bytes);
    let mut compound = cfb::CompoundFile::open(cursor)
        .map_err(|error| format!("{} 不是有效的 OLE 文件：{error}", format.label()))?;
    let preferred = match format {
        DocumentFormat::Doc => "WordDocument",
        DocumentFormat::Ppt => "PowerPoint Document",
        _ => return Err("not a legacy format".into()),
    };
    let mut out = String::new();
    let mut streams: Vec<String> = compound
        .walk()
        .filter_map(|entry| {
            entry
                .is_stream()
                .then(|| entry.path().to_string_lossy().into_owned())
        })
        .collect();
    streams.sort_by_key(|path| path != preferred);
    for stream in streams {
        let mut file = match compound.open_stream(&stream) {
            Ok(file) => file,
            Err(_) => continue,
        };
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let text = printable_runs(&bytes);
        if !text.trim().is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&text);
        }
        if out.len() >= MAX_EXTRACTED_BYTES {
            break;
        }
    }
    Ok((out, true))
}

/// Scans an OLE stream for readable UTF-16LE and single-byte runs. Legacy
/// Office stores text in tagged binary records; this heuristic keeps the
/// readable stretches without trying to implement the full piece-table formats.
fn printable_runs(bytes: &[u8]) -> String {
    let utf16 = utf16_runs(bytes);
    let ascii = ascii_runs(bytes);
    if utf16.len() >= ascii.len() {
        utf16
    } else {
        ascii
    }
}

fn utf16_runs(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut index = 0;
    while index + 1 < bytes.len() {
        let value = u16::from_le_bytes([bytes[index], bytes[index + 1]]);
        let ch = char::from_u32(u32::from(value));
        match ch {
            Some(ch) if !is_junk(ch) => run.push(ch),
            _ => {
                if run.chars().count() >= 4 {
                    out.push_str(&run);
                    out.push('\n');
                }
                run.clear();
            }
        }
        index += 2;
    }
    if run.chars().count() >= 4 {
        out.push_str(&run);
    }
    out
}

fn ascii_runs(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for &byte in bytes {
        let ch = char::from(byte);
        if !byte.is_ascii_control() && !is_junk(ch) {
            run.push(ch);
        } else {
            if run.chars().count() >= 6 {
                out.push_str(&run);
                out.push('\n');
            }
            run.clear();
        }
    }
    if run.chars().count() >= 6 {
        out.push_str(&run);
    }
    out
}

fn is_junk(ch: char) -> bool {
    ch == '\0' || (ch.is_control() && !matches!(ch, '\n' | '\r' | '\t')) || (ch as u32) < 0x20
}

fn clean_text(text: &str, budget: usize) -> String {
    let mut out = String::with_capacity(text.len().min(budget));
    let mut blank = 0;
    for line in text.replace('\r', "\n").lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        if out.len() + line.len() + 1 > budget {
            let room = budget.saturating_sub(out.len());
            out.push_str(&line[..line.floor_char_boundary(room)]);
            break;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out.trim_end().to_owned()
}

/// One configured document-parsing provider. Scripts are stored verbatim in the
/// book; keys are persisted natively and kept in `sessionStorage` on wasm.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct DocProvider {
    pub id: u64,
    pub name: String,
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
    /// Comma-separated extensions (without dots) this provider claims. Empty
    /// handles every format that local extraction could not read.
    #[serde(default)]
    pub extensions: String,
    pub script: String,
}

impl std::fmt::Debug for DocProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DocProvider")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("endpoint", &self.endpoint)
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("extensions", &self.extensions)
            .field("script", &self.script)
            .finish()
    }
}

impl DocProvider {
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            name: "New document parser".into(),
            endpoint: String::new(),
            api_key: String::new(),
            model: String::new(),
            extensions: String::new(),
            script: CUSTOM_DOC_PARSER.into(),
        }
    }

    pub(crate) fn handles(&self, format: DocumentFormat) -> bool {
        self.extensions.trim().is_empty()
            || self.extensions.split(',').map(str::trim).any(|item| {
                item.trim_start_matches('.')
                    .eq_ignore_ascii_case(format.extension())
            })
    }
}

pub(crate) fn active_doc_provider(
    providers: &[DocProvider],
    active: Option<u64>,
    format: DocumentFormat,
) -> Option<&DocProvider> {
    let usable = |provider: &&DocProvider| provider.handles(format);
    active
        .and_then(|id| providers.iter().find(|provider| provider.id == id))
        .filter(|provider| provider.handles(format))
        .or_else(|| {
            providers
                .iter()
                .filter(usable)
                .find(|provider| !provider.api_key.trim().is_empty())
        })
        .or_else(|| providers.iter().find(usable))
}

fn context(
    provider: &DocProvider,
    attachment: &Attachment,
    format: DocumentFormat,
    base64: &str,
    local_text: &str,
) -> Map {
    let mut ctx = Map::new();
    ctx.insert("file_name".into(), Dynamic::from(attachment.name.clone()));
    ctx.insert("mime".into(), Dynamic::from(format.mime().to_owned()));
    ctx.insert(
        "format".into(),
        Dynamic::from(format.extension().to_owned()),
    );
    ctx.insert("size".into(), Dynamic::from(attachment.bytes as i64));
    ctx.insert("data_base64".into(), Dynamic::from(base64.to_owned()));
    ctx.insert("local_text".into(), Dynamic::from(local_text.to_owned()));
    ctx.insert("endpoint".into(), Dynamic::from(provider.endpoint.clone()));
    ctx.insert("api_key".into(), Dynamic::from(provider.api_key.clone()));
    ctx.insert("model".into(), Dynamic::from(provider.model.clone()));
    ctx
}

/// Validates a script before saving: both entry points must exist and
/// `request` must build a usable HTTPS request.
pub(crate) fn validate_adapter(script: &str) -> Result<(), String> {
    crate::adapter::check_script(script, &["request", "parse"])?;
    let provider = DocProvider {
        id: 0,
        name: "validation".into(),
        endpoint: "https://example.test/api".into(),
        api_key: "test".into(),
        model: "test".into(),
        extensions: String::new(),
        script: script.into(),
    };
    let attachment = Attachment::validation("sample.pdf");
    let _ = request_for(&provider, &attachment, DocumentFormat::Pdf, "", "")?;
    Ok(())
}

pub(crate) struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub(crate) fn request_for(
    provider: &DocProvider,
    attachment: &Attachment,
    format: DocumentFormat,
    base64: &str,
    local_text: &str,
) -> Result<Request, String> {
    let ctx = context(provider, attachment, format, base64, local_text);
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

/// Runs `parse(ctx, response)` and accepts either a plain string or a map with
/// a `text` field.
pub(crate) fn parse_for(
    provider: &DocProvider,
    attachment: &Attachment,
    format: DocumentFormat,
    base64: &str,
    local_text: &str,
    status: u16,
    body: &str,
) -> Result<String, String> {
    let ctx = context(provider, attachment, format, base64, local_text);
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
    Ok(clean_text(&text, MAX_EXTRACTED_BYTES))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_blocking(
    provider: &DocProvider,
    attachment: &Attachment,
    format: DocumentFormat,
    base64: &str,
    local_text: &str,
) -> Result<String, String> {
    let request = request_for(provider, attachment, format, base64, local_text)?;
    let http = crate::adapter::Request {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body: request.body,
    };
    let (status, body) = crate::adapter::send_blocking(&http, std::time::Duration::from_secs(60))?;
    parse_for(
        provider, attachment, format, base64, local_text, status, &body,
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn run_web(
    provider: &DocProvider,
    attachment: &Attachment,
    format: DocumentFormat,
    base64: &str,
    local_text: &str,
) -> Result<String, String> {
    let request = request_for(provider, attachment, format, base64, local_text)?;
    let http = crate::adapter::Request {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body: request.body,
    };
    let (status, body) =
        crate::adapter::send_web(&http, std::time::Duration::from_secs(60)).await?;
    parse_for(
        provider, attachment, format, base64, local_text, status, &body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, text) in entries {
                writer.start_file(*name, options).unwrap();
                writer.write_all(text.as_bytes()).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    /// A valid one-page PDF with a real xref table. `pdf-extract` is pure
    /// in-memory parsing, so the same fixture must work in the browser build.
    fn minimal_pdf() -> Vec<u8> {
        let content = "BT /F1 24 Tf 20 100 Td (Hello PDF) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            concat!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] ",
                "/Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            )
            .to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            out.extend_from_slice(object.as_bytes());
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let size = objects.len() + 1;
        out.extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n")
                .as_bytes(),
        );
        out
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pdf_text_layer_is_extracted() {
        let bytes = minimal_pdf();
        let out = extract_local(DocumentFormat::Pdf, &bytes, MAX_EXTRACTED_BYTES);
        assert!(out.error.is_none(), "{out:?}");
        assert!(out.text.contains("Hello PDF"), "{:?}", out.text);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pdf_pages_render_to_png_for_the_vision_path() {
        let rendered = render_pdf_pages("scan.pdf", &minimal_pdf()).expect("render pages");
        assert_eq!(rendered.total_pages, 1);
        assert!(!rendered.truncated);
        assert_eq!(rendered.images.len(), 1);
        assert_eq!(rendered.images[0].media, crate::vision::ImageMedia::Png);
        assert!(rendered.images[0].name.contains("第 1 页"));
        use base64::Engine as _;
        let png = base64::engine::general_purpose::STANDARD
            .decode(&rendered.images[0].base64)
            .expect("base64 png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn docx_paragraphs_and_tabs_are_extracted() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>第一段</w:t></w:r></w:p><w:p><w:r><w:t>Hello</w:t></w:r><w:r><w:tab/><w:t>World</w:t></w:r></w:p></w:body></w:document>"#;
        let bytes = zip_with(&[("word/document.xml", xml)]);
        let out = extract_local(DocumentFormat::Docx, &bytes, MAX_EXTRACTED_BYTES);
        assert!(out.error.is_none(), "{out:?}");
        assert!(out.text.contains("第一段"));
        assert!(out.text.contains("Hello World"), "{:?}", out.text);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pptx_slides_keep_their_order() {
        let slide = |text: &str| {
            format!(
                r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
            )
        };
        let bytes = zip_with(&[
            ("ppt/slides/slide2.xml", &slide("Second")),
            ("ppt/slides/slide1.xml", &slide("First")),
        ]);
        let out = extract_local(DocumentFormat::Pptx, &bytes, MAX_EXTRACTED_BYTES);
        assert!(out.error.is_none(), "{out:?}");
        assert!(
            out.text.find("First").unwrap() < out.text.find("Second").unwrap(),
            "{:?}",
            out.text
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unsupported_or_empty_documents_report_an_error() {
        let out = extract_local(DocumentFormat::Pdf, b"not a pdf", MAX_EXTRACTED_BYTES);
        assert!(out.error.is_some());
        assert!(out.text.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn custom_parser_round_trips_through_request_and_parse() {
        let script = r#"
            fn request(ctx) {
                #{ method: "POST", url: "https://example.test/parse",
                   headers: #{ "Content-Type": "application/json" },
                   body: json_encode(#{ name: ctx.file_name, size: ctx.size }) }
            }
            fn parse(ctx, response) {
                let data = parse_json(response.body);
                #{ text: data.text }
            }
        "#;
        let provider = DocProvider {
            id: 1,
            name: "test".into(),
            endpoint: String::new(),
            api_key: String::new(),
            model: String::new(),
            extensions: String::new(),
            script: script.into(),
        };
        let attachment = Attachment::validation("a.pdf");
        let request = request_for(&provider, &attachment, DocumentFormat::Pdf, "", "").unwrap();
        assert_eq!(request.method, "POST");
        assert!(String::from_utf8(request.body).unwrap().contains("a.pdf"));
        let text = parse_for(
            &provider,
            &attachment,
            DocumentFormat::Pdf,
            "",
            "",
            200,
            r#"{"text":"解析结果"}"#,
        )
        .unwrap();
        assert_eq!(text, "解析结果");
    }
}
