use super::review::*;
use super::support::*;
use super::*;

pub(crate) fn start(
    request: impl Into<ConfiguredRun>,
    task: RunTask,
    emit: impl FnMut(RunEvent) + Send + 'static,
) {
    let request = request.into();
    #[cfg(not(target_arch = "wasm32"))]
    start_native(request, task, emit);
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(run_task(request, task, emit));
}

async fn run_task(request: ConfiguredRun, task: RunTask, emit: impl FnMut(RunEvent)) {
    let _ = Abortable::new(run(request, task.signals, emit), task.registration).await;
}

/// The rig run takes over this worker thread; the UI thread only drains its mailbox.
#[cfg(not(target_arch = "wasm32"))]
fn start_native(
    request: ConfiguredRun,
    task: RunTask,
    emit: impl FnMut(RunEvent) + Send + 'static,
) {
    use std::sync::{Mutex, PoisonError};

    // The worker takes the emitter on entry. If the OS refuses the thread, the
    // untouched slot lets this call still deliver one terminal error.
    let emit = Arc::new(Mutex::new(Some(emit)));
    let worker_emit = Arc::clone(&emit);
    let worker = std::thread::Builder::new()
        .name("ziel-rig".into())
        .spawn(move || {
            let emit = worker_emit
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(emit) = emit {
                futures::executor::block_on(run_task(request, task, emit));
            }
        });
    if let Err(error) = worker {
        let mut slot = emit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(mut emit) = slot.take() {
            emit(RunEvent::Provider(ProviderEvent::Error(ProviderError {
                kind: ErrorKind::Disconnected,
                message: format!("无法启动模型线程：{error}"),
            })));
        }
    }
}

async fn run(configured: ConfiguredRun, signals: Arc<Signals>, mut emit: impl FnMut(RunEvent)) {
    let ConfiguredRun {
        request,
        runtime:
            RuntimeOptions {
                prompts,
                review,
                mcp,
            },
    } = configured;
    let cancel = Arc::clone(&signals.cancel);
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let RunRequest {
        base_url,
        api_key,
        model,
        model_label,
        search,
        messages,
        attachments,
        pane_control,
        terminal_input,
        desktop,
        workspace,
    } = request;
    let prepared = match prepare(&messages) {
        Ok(prepared) => prepared,
        Err(error) => {
            emit(RunEvent::Provider(ProviderEvent::Error(error)));
            return;
        }
    };

    let mut tools = Vec::new();
    // The browser build never registers the desktop tool, but the captured
    // description still belongs to the run snapshot; read it to keep the field
    // meaningful on both targets.
    #[cfg(target_arch = "wasm32")]
    let _ = &prompts.desktop_description;
    let search_sources = Arc::new(Mutex::new(Vec::<SourceRef>::new()));
    let has_search = search.is_some();
    if let Some(search) = search {
        tools.push(
            WebSearchTool {
                provider: search.provider,
                count: websearch::DEFAULT_SEARCH_COUNT,
                prose: Arc::new(SearchProse {
                    empty_query: prompts.web_search_empty_query,
                    no_results: prompts.web_search_no_results,
                    failure: prompts.web_search_failure,
                    evidence: prompts.web_search_evidence,
                }),
                sources: Arc::clone(&search_sources),
            }
            .into_tool(prompts.web_search_description),
        );
    }
    let offer_skills = attachments.has_unparsed_documents()
        || pane_control.is_some()
        || !prompts.local_skills.is_empty();
    if let Some(control) = pane_control {
        tools.push(pane_tool(control, terminal_input, prompts.pane_description));
    }
    // Native-only: the browser build cannot spawn the agent-desktop process.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(desktop) = desktop {
        tools.push(desktop_tool(desktop, prompts.desktop_description));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = desktop;
    // Native-only workspace tools are registered by permission tier. The wasm
    // build's Access constructor always returns None, so this is a no-op there.
    if let Some(workspace) = workspace {
        tools.extend(crate::workspace_tools::tools(workspace));
    }
    if let Some(mcp) = mcp {
        tools.push(crate::mcp::tool(mcp));
    }
    // Read-only discovery documents the pane contract and explains what users
    // can do if the attachment fallback chain cannot read a file.
    if offer_skills {
        tools.extend(crate::skills::tools(
            prompts.find_skills_description,
            prompts.read_skill_description,
            prompts.skills,
            prompts.local_skills,
        ));
    }
    let endpoint = Endpoint {
        base_url: base_url.clone(),
        api_key: api_key.clone(),
        model,
    };
    let agent = match Agent::new(endpoint, prepared.preamble, tools) {
        Ok(agent) => agent,
        Err(error) => {
            emit(RunEvent::Provider(ProviderEvent::Error(map_error(error))));
            return;
        }
    };
    let history = prepared.history;
    let mut prompt_text = prepared.prompt;
    let mut images = attachments.images;
    let mut native_documents: Vec<NativeDocument> = Vec::new();
    let mut rendered_pdfs: Vec<RenderedPdfStage> = Vec::new();
    let mut notice_budget = 32 * 1024;
    let vision = attachments.vision;
    let image_fallback = ImageFallback {
        provider: attachments.image_provider.as_ref(),
        question: &attachments.question,
        reference: &prompts.image_reference,
    };
    let document_reference = prompts.document_reference.as_str();

    for notice in attachments.notices {
        emit(RunEvent::Notice(notice));
    }

    // Provider-native document parsing comes first: DeepSeek accepts original
    // PDF/Word/PowerPoint files through its Files API, and OpenAI-compatible
    // endpoints may take a PDF part inline. Only when that path is unavailable
    // or rejected do we fall back to local text, page images or a Rhai parser.
    let native_route = crate::provider_files::route(&base_url);
    let can_use_images = vision != Some(false) || image_fallback.provider.is_some();
    for document in attachments.documents {
        if !document.native {
            let mut state = FallbackState {
                emit: &mut emit,
                prompt_text: &mut prompt_text,
                images: &mut images,
                rendered_pdfs: &mut rendered_pdfs,
                notice_budget: &mut notice_budget,
                cancel: &cancel,
                reference: document_reference,
            };
            fallback_document(&mut state, document, can_use_images).await;
            continue;
        }
        match native_route {
            crate::provider_files::NativeFiles::DeepSeek => {
                let upload = match document.bytes() {
                    Ok(bytes) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        let result = crate::provider_files::upload_blocking(
                            &base_url,
                            &api_key,
                            &document.name,
                            document.format,
                            &bytes,
                        );
                        #[cfg(target_arch = "wasm32")]
                        let result = crate::provider_files::upload_web(
                            &base_url,
                            &api_key,
                            &document.name,
                            document.format,
                            &bytes,
                        )
                        .await;
                        result
                    }
                    Err(error) => Err(error),
                };
                match upload {
                    Ok(id) => native_documents.push(NativeDocument::FileId { document, id }),
                    Err(error) => {
                        emit(RunEvent::Notice(ReplyNotice {
                            kind: NoticeKind::DocumentUploadFailed,
                            subject: document.name.clone(),
                            detail: error,
                        }));
                        let mut state = FallbackState {
                            emit: &mut emit,
                            prompt_text: &mut prompt_text,
                            images: &mut images,
                            rendered_pdfs: &mut rendered_pdfs,
                            notice_budget: &mut notice_budget,
                            cancel: &cancel,
                            reference: document_reference,
                        };
                        fallback_document(&mut state, document, can_use_images).await;
                    }
                }
            }
            crate::provider_files::NativeFiles::PdfInline
                if document.format == crate::documents::DocumentFormat::Pdf =>
            {
                native_documents.push(NativeDocument::Inline(document));
            }
            _ => {
                let mut state = FallbackState {
                    emit: &mut emit,
                    prompt_text: &mut prompt_text,
                    images: &mut images,
                    rendered_pdfs: &mut rendered_pdfs,
                    notice_budget: &mut notice_budget,
                    cancel: &cancel,
                    reference: document_reference,
                };
                fallback_document(&mut state, document, can_use_images).await;
            }
        }
    }

    // The model advertises no vision, so do not waste a round-trip on an image
    // request it will reject. The provider fallback still runs below.
    if vision == Some(false) && !images.is_empty() {
        emit(RunEvent::Notice(ReplyNotice {
            kind: NoticeKind::ImagePrimaryUnsupported,
            subject: model_label.clone(),
            detail: String::new(),
        }));
        let failed = transcribe_images(
            &mut emit,
            &mut prompt_text,
            &mut images,
            &image_fallback,
            &cancel,
            &mut notice_budget,
        )
        .await;
        finish_failed_rendered_pdfs(
            &mut emit,
            &mut prompt_text,
            &mut rendered_pdfs,
            &failed,
            &cancel,
            &mut notice_budget,
            document_reference,
        )
        .await;
    }

    let mut corrected_tool_name = false;
    let mut image_fallback_attempted = false;
    let mut document_fallback_attempted = false;
    let mut emitted_token = false;
    let mut review_answer = review.as_ref().map(|_| ReviewAnswer::default());

    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let mut request = Request::new(prompt_parts(&prompt_text, &images, &native_documents));
        request.history = history.clone();
        let mut steered = None;
        let outcome = agent
            .run_with_cancel(
                request,
                || cancel.load(Ordering::Relaxed),
                |event| {
                    if cancel.load(Ordering::Relaxed) {
                        return ControlFlow::Break(());
                    }
                    let event = match event {
                        CoreEvent::Text(text) => {
                            emitted_token = true;
                            if let Some(answer) = &mut review_answer {
                                answer.push(&text);
                            }
                            ProviderEvent::Token(text)
                        }
                        CoreEvent::ReasoningStarted => ProviderEvent::ThinkingStarted,
                        CoreEvent::Reasoning(text) => ProviderEvent::Thinking(text),
                        CoreEvent::ReasoningEnded => ProviderEvent::ThinkingEnded,
                        CoreEvent::Usage(usage) => ProviderEvent::Usage(crate::provider::Usage {
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                            total_tokens: usage.total_tokens,
                            cached_input_tokens: usage.cached_input_tokens,
                            reasoning_tokens: usage.reasoning_tokens,
                        }),
                        CoreEvent::ToolBatchCommitted => {
                            steered = signals.steer_row();
                            return if steered.is_some() {
                                ControlFlow::Break(())
                            } else {
                                ControlFlow::Continue(())
                            };
                        }
                        _ => return ControlFlow::Continue(()),
                    };
                    emit(RunEvent::Provider(event));
                    ControlFlow::Continue(())
                },
            )
            .await;
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        match (outcome, steered) {
            (Ok(RunEnd::Completed), _) => {
                emit_sources(&search_sources, &mut emit);
                if let (Some(review), Some(answer)) = (review, review_answer) {
                    // The primary finished without a steerable tool boundary.
                    // Honor the row now rather than starting the second request.
                    run_review(review, answer, &signals, &mut emit).await;
                } else if !cancel.load(Ordering::Relaxed) {
                    emit(done());
                }
                return;
            }
            (Ok(RunEnd::Interrupted), Some(row)) => {
                emit_sources(&search_sources, &mut emit);
                emit(RunEvent::Steered(row));
                return;
            }
            (Ok(_), _) => {
                emit(RunEvent::Provider(ProviderEvent::Error(protocol_error(
                    "模型流意外结束",
                ))));
                return;
            }
            (Err(CoreError::UnknownTool { name, .. }), _)
                if has_search
                    && !corrected_tool_name
                    && !emitted_token
                    && !prompts.tool_retry_hint.trim().is_empty() =>
            {
                corrected_tool_name = true;
                prompt_text.push_str("\n\n");
                prompt_text.push_str(&prompts.tool_retry_hint.replace("{tool_name}", &name));
            }
            (Err(error), _) => {
                // A provider that cannot accept a modality rejects the whole
                // request before emitting tokens. Retry once per modality with
                // the fallback transcript, never after visible output (that
                // would duplicate the answer).
                if !emitted_token && let Some(detail) = super::support::modality_error(&error) {
                    if !image_fallback_attempted
                        && !images.is_empty()
                        && attachment_flow::unsupported_image_error(&detail)
                    {
                        image_fallback_attempted = true;
                        emit(RunEvent::Notice(ReplyNotice {
                            kind: NoticeKind::ImagePrimaryUnsupported,
                            subject: model_label.clone(),
                            detail: detail.clone(),
                        }));
                        let failed = transcribe_images(
                            &mut emit,
                            &mut prompt_text,
                            &mut images,
                            &image_fallback,
                            &cancel,
                            &mut notice_budget,
                        )
                        .await;
                        finish_failed_rendered_pdfs(
                            &mut emit,
                            &mut prompt_text,
                            &mut rendered_pdfs,
                            &failed,
                            &cancel,
                            &mut notice_budget,
                            document_reference,
                        )
                        .await;
                        continue;
                    }
                    if !document_fallback_attempted
                        && !native_documents.is_empty()
                        && attachment_flow::unsupported_document_error(&detail)
                    {
                        document_fallback_attempted = true;
                        emit(RunEvent::Notice(ReplyNotice {
                            kind: NoticeKind::DocumentNativeFailed,
                            subject: model_label.clone(),
                            detail: detail.clone(),
                        }));
                        for native in native_documents.drain(..) {
                            let mut state = FallbackState {
                                emit: &mut emit,
                                prompt_text: &mut prompt_text,
                                images: &mut images,
                                rendered_pdfs: &mut rendered_pdfs,
                                notice_budget: &mut notice_budget,
                                cancel: &cancel,
                                reference: document_reference,
                            };
                            fallback_document(&mut state, native.into_document(), can_use_images)
                                .await;
                        }
                        if vision == Some(false) && !images.is_empty() {
                            let failed = transcribe_images(
                                &mut emit,
                                &mut prompt_text,
                                &mut images,
                                &image_fallback,
                                &cancel,
                                &mut notice_budget,
                            )
                            .await;
                            finish_failed_rendered_pdfs(
                                &mut emit,
                                &mut prompt_text,
                                &mut rendered_pdfs,
                                &failed,
                                &cancel,
                                &mut notice_budget,
                                document_reference,
                            )
                            .await;
                        }
                        continue;
                    }
                }
                emit(RunEvent::Provider(ProviderEvent::Error(map_error(error))));
                return;
            }
        }
    }
}
