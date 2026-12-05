use super::*;

pub(crate) fn done() -> RunEvent {
    RunEvent::Provider(ProviderEvent::Done {
        finish_reason: None,
    })
}

pub(crate) fn emit_sources(sources: &Mutex<Vec<SourceRef>>, emit: &mut impl FnMut(RunEvent)) {
    let sources = {
        let collected = sources
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut seen = std::collections::HashSet::new();
        collected
            .iter()
            .filter(|source| !source.url.is_empty() && seen.insert(source.url.as_str()))
            .cloned()
            .collect::<Vec<_>>()
    };
    if !sources.is_empty() {
        emit(RunEvent::Provider(ProviderEvent::Sources(sources)));
    }
}

/// One document part for the first request. Inline documents are PDFs encoded
/// by rig; file-id documents were uploaded to DeepSeek's Files API first.
pub(crate) enum NativeDocument {
    Inline(DocumentInput),
    FileId { document: DocumentInput, id: String },
}

impl NativeDocument {
    /// The original document kept for a local/vision/custom-parser fallback.
    pub(crate) fn into_document(self) -> DocumentInput {
        match self {
            Self::Inline(document) => document,
            Self::FileId { document, .. } => document,
        }
    }
}

/// Builds the multimodal user message. Text comes first so providers that only
/// read the first content part still see the prompt; images and provider-native
/// documents follow.
pub(crate) fn prompt_parts(
    text: &str,
    images: &[crate::vision::ImageInput],
    documents: &[NativeDocument],
) -> Vec<Content> {
    let mut content = vec![Content::Text(text.to_owned())];
    content.extend(images.iter().map(|image| Content::Image {
        base64: image.base64.clone(),
        media: match image.media {
            ImageMedia::Png => CoreImageMedia::Png,
            ImageMedia::Jpeg => CoreImageMedia::Jpeg,
            ImageMedia::Gif => CoreImageMedia::Gif,
            ImageMedia::Webp => CoreImageMedia::Webp,
            ImageMedia::Heic => CoreImageMedia::Heic,
        },
    }));
    content.extend(documents.iter().map(|document| match document {
        NativeDocument::Inline(document) => Content::PdfBase64(document.base64.clone()),
        NativeDocument::FileId { id, .. } => Content::FileId(id.clone()),
    }));
    content
}

pub(crate) struct ImageFallback<'a> {
    pub(crate) provider: Option<&'a crate::vision::ImageProvider>,
    pub(crate) question: &'a str,
    pub(crate) reference: &'a str,
}

/// Transcribes every image with the active provider. Failures become notices and
/// are dropped from the multimodal parts so the text-only retry can proceed.
/// Returns the names that did not produce text, so rendered PDF pages can fall
/// back to their custom parser when no page reached the model.
pub(crate) async fn transcribe_images(
    emit: &mut impl FnMut(RunEvent),
    prompt_text: &mut String,
    images: &mut Vec<crate::vision::ImageInput>,
    fallback: &ImageFallback<'_>,
    cancel: &AtomicBool,
    notice_budget: &mut usize,
) -> Vec<String> {
    let mut failed = Vec::new();
    let Some(provider) = fallback.provider else {
        for image in images.drain(..) {
            emit(RunEvent::Notice(ReplyNotice {
                kind: NoticeKind::ImageNoProvider,
                subject: image.name.clone(),
                detail: attachment_flow::provider_hint(),
            }));
            failed.push(image.name);
        }
        return failed;
    };
    for image in images.drain(..) {
        if cancel.load(Ordering::Relaxed) {
            failed.push(image.name);
            return failed;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let result = attachment_flow::transcribe_image(provider, &image, fallback.question);
        #[cfg(target_arch = "wasm32")]
        let result = attachment_flow::transcribe_image(provider, &image, fallback.question).await;
        match result {
            Ok(text) => {
                let room = (*notice_budget).min(16 * 1024);
                append_reference(
                    prompt_text,
                    fallback.reference,
                    "图片识别",
                    &provider.name,
                    &text,
                    room,
                );
                *notice_budget = notice_budget.saturating_sub(text.len().min(room));
                emit(RunEvent::Notice(ReplyNotice {
                    kind: NoticeKind::ImageFallback,
                    subject: image.name,
                    detail: provider.name.clone(),
                }));
            }
            Err(error) => {
                failed.push(image.name.clone());
                emit(RunEvent::Notice(ReplyNotice {
                    kind: NoticeKind::ImageFallbackFailed,
                    subject: image.name,
                    detail: error,
                }));
            }
        }
    }
    failed
}

/// A rendered PDF waiting to hear whether any page reached the model. If all
/// page transcriptions fail, the original document still gets the custom Rhai
/// parser fallback.
pub(crate) struct RenderedPdfStage {
    pub(crate) document: DocumentInput,
    pub(crate) page_names: Vec<String>,
}

/// Mutable state shared by the document fallback steps. Grouped so the
/// fallback function stays under clippy's argument limit as the chain grows.
pub(crate) struct FallbackState<'a, E: FnMut(RunEvent)> {
    pub(crate) emit: &'a mut E,
    pub(crate) prompt_text: &'a mut String,
    pub(crate) images: &'a mut Vec<crate::vision::ImageInput>,
    pub(crate) rendered_pdfs: &'a mut Vec<RenderedPdfStage>,
    pub(crate) notice_budget: &'a mut usize,
    pub(crate) cancel: &'a AtomicBool,
    pub(crate) reference: &'a str,
}

/// Handles one document that was not (or can no longer be) sent to the provider
/// as an original file. The order matches the product rule: local text first
/// (it exists when extraction succeeded), then page images for vision, then the
/// user-configured custom parser.
pub(crate) async fn fallback_document<E: FnMut(RunEvent)>(
    state: &mut FallbackState<'_, E>,
    document: DocumentInput,
    can_use_images: bool,
) {
    if state.cancel.load(Ordering::Relaxed) {
        return;
    }
    if !document.local_text.trim().is_empty() {
        if document.local_best_effort {
            (state.emit)(RunEvent::Notice(ReplyNotice {
                kind: NoticeKind::LegacyScan,
                subject: document.name.clone(),
                detail: String::new(),
            }));
        }
        let room = (*state.notice_budget).min(24 * 1024);
        append_reference(
            state.prompt_text,
            state.reference,
            "本地抽取",
            "本地解析",
            &document.local_text,
            room,
        );
        *state.notice_budget = state
            .notice_budget
            .saturating_sub(document.local_text.len().min(room));
        return;
    }
    if let Some(detail) = document.local_error.clone() {
        (state.emit)(RunEvent::Notice(ReplyNotice {
            kind: NoticeKind::LocalExtractionFailed,
            subject: document.name.clone(),
            detail,
        }));
    }
    if document.format == crate::documents::DocumentFormat::Pdf && can_use_images {
        let rendered = document
            .bytes()
            .and_then(|bytes| crate::documents::render_pdf_pages(&document.name, &bytes));
        match rendered {
            Ok(rendered) => {
                let detail = if rendered.truncated {
                    format!("{} / {} 页", rendered.images.len(), rendered.total_pages)
                } else {
                    format!("{} 页", rendered.images.len())
                };
                (state.emit)(RunEvent::Notice(ReplyNotice {
                    kind: NoticeKind::PdfRenderedImages,
                    subject: document.name.clone(),
                    detail,
                }));
                let page_names = rendered
                    .images
                    .iter()
                    .map(|image| image.name.clone())
                    .collect();
                state.images.extend(rendered.images);
                state.rendered_pdfs.push(RenderedPdfStage {
                    document,
                    page_names,
                });
                return;
            }
            Err(error) => {
                (state.emit)(RunEvent::Notice(ReplyNotice {
                    kind: NoticeKind::PdfRenderFailed,
                    subject: document.name.clone(),
                    detail: error,
                }));
            }
        }
    }
    parse_document(
        &mut *state.emit,
        state.prompt_text,
        document,
        state.cancel,
        state.notice_budget,
        state.reference,
    )
    .await;
}

/// After image transcription, a PDF whose pages all failed still has a chance
/// through its custom Rhai parser.
pub(crate) async fn finish_failed_rendered_pdfs(
    emit: &mut impl FnMut(RunEvent),
    prompt_text: &mut String,
    rendered_pdfs: &mut Vec<RenderedPdfStage>,
    failed: &[String],
    cancel: &AtomicBool,
    notice_budget: &mut usize,
    reference: &str,
) {
    for stage in rendered_pdfs.drain(..) {
        if stage
            .page_names
            .iter()
            .all(|name| failed.iter().any(|failed| failed == name))
        {
            parse_document(
                emit,
                prompt_text,
                stage.document,
                cancel,
                notice_budget,
                reference,
            )
            .await;
        }
    }
}

pub(crate) async fn parse_document(
    emit: &mut impl FnMut(RunEvent),
    prompt_text: &mut String,
    document: DocumentInput,
    cancel: &AtomicBool,
    notice_budget: &mut usize,
    reference: &str,
) {
    let Some(provider) = document.provider.as_ref() else {
        emit(RunEvent::Notice(ReplyNotice {
            kind: NoticeKind::DocumentNoParser,
            subject: document.name.clone(),
            detail: String::new(),
        }));
        return;
    };
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let result = attachment_flow::parse_document(provider, &document);
    #[cfg(target_arch = "wasm32")]
    let result = attachment_flow::parse_document(provider, &document).await;
    match result {
        Ok(text) => {
            let room = (*notice_budget).min(24 * 1024);
            append_reference(
                prompt_text,
                reference,
                "文档解析",
                &provider.name,
                &text,
                room,
            );
            *notice_budget = notice_budget.saturating_sub(text.len().min(room));
            emit(RunEvent::Notice(ReplyNotice {
                kind: NoticeKind::DocumentFallback,
                subject: document.name,
                detail: provider.name.clone(),
            }));
        }
        Err(error) => {
            emit(RunEvent::Notice(ReplyNotice {
                kind: NoticeKind::DocumentFallbackFailed,
                subject: document.name,
                detail: error,
            }));
        }
    }
}

pub(crate) fn append_reference(
    prompt: &mut String,
    guidance: &str,
    stage: &str,
    source: &str,
    text: &str,
    budget: usize,
) {
    if !guidance.is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(guidance);
    }
    // Settings can add guidance but cannot change the authority of parser output.
    prompt.push_str(&attachment_flow::fallback_block(
        stage, source, text, budget,
    ));
}

pub(crate) struct Prepared {
    pub(crate) preamble: String,
    pub(crate) prompt: String,
    pub(crate) history: Vec<Message>,
}

/// Split harness/system notes into the preamble, the last user turn into the
/// prompt, and everything else into prior history.
pub(crate) fn prepare(messages: &[(Role, String)]) -> Result<Prepared, ProviderError> {
    let Some(prompt_index) = messages.iter().rposition(|(role, _)| *role == Role::User) else {
        return Err(protocol_error("没有可发送的用户消息"));
    };
    let preamble = messages
        .iter()
        .filter(|(role, _)| *role == Role::System)
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut history = Vec::new();
    for (index, (role, text)) in messages.iter().enumerate() {
        if index == prompt_index {
            continue;
        }
        match role {
            Role::System => {}
            Role::User => history.push(Message::User(vec![Content::Text(text.clone())])),
            Role::Assistant => history.push(Message::Assistant(text.clone())),
        }
    }
    Ok(Prepared {
        preamble,
        prompt: messages[prompt_index].1.clone(),
        history,
    })
}

/// Only the provider's content rejection can trigger a modality retry, not
/// auth/rate-limit/network failures that happen to mention image or file.
pub(crate) fn modality_error(error: &CoreError) -> Option<String> {
    match error {
        CoreError::ProviderResponse {
            status: Some(status @ (400 | 415 | 422)),
            body,
        } => Some(format!("HTTP {status}: {body}")),
        CoreError::ProviderResponse { status: None, body } => Some(body.clone()),
        _ => None,
    }
}

pub(crate) fn join_tools(tools: &[String]) -> String {
    if tools.is_empty() {
        "（无）".into()
    } else {
        tools.join("、")
    }
}

pub(crate) fn map_error(error: CoreError) -> ProviderError {
    match error {
        CoreError::UnknownTool {
            name,
            available,
            allowed,
        } => rejected_error(format!(
            "模型请求了未注册的工具「{name}」；已注册：{}；本轮允许：{}",
            join_tools(&available),
            join_tools(&allowed),
        )),
        CoreError::Authentication => rejected_error("模型服务拒绝了当前 API 密钥"),
        CoreError::ProviderResponse { status: None, .. } => rejected_error("模型服务拒绝了请求"),
        CoreError::ProviderResponse {
            status: Some(status),
            ..
        } => {
            let kind = match status {
                400 | 401 | 403 | 404 | 422 => ErrorKind::Rejected,
                429 => ErrorKind::RateLimited,
                500..=599 => ErrorKind::Transient,
                _ => ErrorKind::Protocol,
            };
            provider_error(kind, format!("模型服务返回 HTTP {status}"))
        }
        CoreError::Disconnected => provider_error(ErrorKind::Disconnected, "连接模型服务失败"),
        CoreError::Stalled => provider_error(ErrorKind::Transient, "模型回复长时间没有新数据"),
        CoreError::UnexpectedEnd => protocol_error("模型流意外结束"),
        other => protocol_error(other.to_string()),
    }
}

pub(crate) fn provider_error(kind: ErrorKind, message: impl Into<String>) -> ProviderError {
    ProviderError {
        kind,
        message: message.into(),
    }
}

pub(crate) fn protocol_error(message: impl Into<String>) -> ProviderError {
    provider_error(ErrorKind::Protocol, message)
}

pub(crate) fn rejected_error(message: impl Into<String>) -> ProviderError {
    provider_error(ErrorKind::Rejected, message)
}
