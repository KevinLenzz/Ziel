use super::*;

impl Harness {
    /// Starts, stops and advances microphone recording and transcription. The
    /// state machine is polled every frame even when the composer is not drawn,
    /// and each request repaints only while it is waiting, so an idle app does
    /// not spin.
    pub(crate) fn poll_voice(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let state = mem::replace(&mut self.voice, VoiceInput::Idle);
        self.voice = match state {
            VoiceInput::Idle => VoiceInput::Idle,
            VoiceInput::Starting {
                thread,
                mut recording,
            } => match recording.poll_ready() {
                None => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    VoiceInput::Starting { thread, recording }
                }
                Some(Ok(())) => {
                    self.status = i18n::t(lang, Key::VoiceMicStart).into();
                    VoiceInput::Recording { thread, recording }
                }
                Some(Err(error)) => {
                    self.status = Notice::Error(error.into());
                    VoiceInput::Idle
                }
            },
            VoiceInput::Recording { thread, recording } => {
                if recording.elapsed() >= crate::voice::MAX_RECORDING {
                    let receiver = recording.stop(ctx);
                    self.status = i18n::t(lang, Key::VoiceMicTooLong).into();
                    VoiceInput::Stopping { thread, receiver }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    VoiceInput::Recording { thread, recording }
                }
            }
            VoiceInput::Stopping { thread, receiver } => match receiver.try_recv() {
                Ok(Ok(clip)) => match crate::voice::active_provider(&self.book.voice_providers) {
                    Some(provider) => {
                        let provider = provider.clone();
                        let language = self.book.voice_language.clone();
                        let receiver = crate::voice::spawn(ctx, provider, clip, language);
                        VoiceInput::Transcribing { thread, receiver }
                    }
                    None => {
                        self.status = Notice::Error(i18n::t(lang, Key::VoiceMicNoProvider).into());
                        VoiceInput::Idle
                    }
                },
                Ok(Err(error)) => {
                    self.status = Notice::Error(error.into());
                    VoiceInput::Idle
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    VoiceInput::Stopping { thread, receiver }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = Notice::Error(i18n::t(lang, Key::VoiceInterrupted).into());
                    VoiceInput::Idle
                }
            },
            VoiceInput::Transcribing { thread, receiver } => match receiver.try_recv() {
                Ok(Ok(text)) => {
                    let text = text.trim();
                    if text.is_empty() {
                        self.status = i18n::t(lang, Key::VoiceMicEmpty).into();
                    } else {
                        self.append_transcript(thread, text);
                        self.status = i18n::t(lang, Key::VoiceMicDone).into();
                    }
                    VoiceInput::Idle
                }
                Ok(Err(error)) => {
                    let detail = i18n::transcription_error(lang, error);
                    self.status = Notice::Error(
                        format!("{}: {detail}", i18n::t(lang, Key::VoiceMicFailed)).into(),
                    );
                    VoiceInput::Idle
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    VoiceInput::Transcribing { thread, receiver }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = Notice::Error(i18n::t(lang, Key::VoiceInterrupted).into());
                    VoiceInput::Idle
                }
            },
        };
    }

    /// Inserts a finished transcript at the end of the target thread's draft. A
    /// session switch during transcription must not paste into the wrong
    /// composer, and a deleted target is ignored rather than resurrected.
    pub(crate) fn append_transcript(&mut self, thread: u64, text: &str) {
        let active = self.book.sessions[self.selected].thread().id;
        if thread == active {
            push_transcript(&mut self.draft, text);
            self.focus_composer = true;
        } else if self.book.owner(thread).is_some() {
            let draft = self.controls.drafts.entry(thread).or_default();
            push_transcript(draft, text);
        }
    }

    /// Handles a composer microphone click. A second click cancels a pending
    /// permission request or stops an active recording; busy states ignore
    /// clicks so a second request cannot overlap the first.
    pub(crate) fn toggle_voice(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let state = mem::replace(&mut self.voice, VoiceInput::Idle);
        self.voice = match state {
            VoiceInput::Idle => match crate::voice::active_provider(&self.book.voice_providers) {
                None => {
                    self.status = Notice::Error(i18n::t(lang, Key::VoiceMicNoProvider).into());
                    VoiceInput::Idle
                }
                Some(provider) => match crate::voice::check_configuration(provider) {
                    Ok(()) => {
                        let thread = self.book.sessions[self.selected].thread().id;
                        let recording = crate::voice::Recording::start(ctx);
                        VoiceInput::Starting { thread, recording }
                    }
                    Err(error) => {
                        self.status = Notice::Error(i18n::transcription_error(lang, error).into());
                        VoiceInput::Idle
                    }
                },
            },
            VoiceInput::Starting { recording, .. } => {
                drop(recording);
                self.status = i18n::t(lang, Key::VoiceMicCancel).into();
                VoiceInput::Idle
            }
            VoiceInput::Recording { thread, recording } => {
                let receiver = recording.stop(ctx);
                VoiceInput::Stopping { thread, receiver }
            }
            other => other,
        };
        ctx.request_repaint();
    }

    pub(crate) fn poll_discovery(&mut self) {
        if self.controls.discoveries.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        for (id, rx) in &self.controls.discoveries {
            match rx.try_recv() {
                Ok(result) => ready.push((id.clone(), result)),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => ready.push((
                    id.clone(),
                    Err(ProviderError {
                        kind: ErrorKind::Disconnected,
                        message: "模型目录连接中断".into(),
                    }),
                )),
            }
        }
        for (id, result) in ready {
            self.controls.discoveries.remove(&id);
            let fallback = self.book.cached_models(&id);
            let discovery = provider::resolve_catalog(result, &fallback);
            let fallback_tip = if discovery.models.is_empty() {
                i18n::t(self.book.language, Key::ModelsNotDiscovered)
            } else {
                i18n::t(self.book.language, Key::ModelsCached)
            };
            let refreshed = matches!(discovery.source, provider::CatalogSource::Discovered);
            self.status = match discovery.source {
                provider::CatalogSource::Discovered => {
                    format!("发现 {} 个模型；请选择会话所用模型", discovery.models.len()).into()
                }
                provider::CatalogSource::Fallback(Some(error)) => {
                    format!("发现失败：{}；{fallback_tip}", error.message).into()
                }
                provider::CatalogSource::Fallback(None) => {
                    format!("端点没有返回模型；{fallback_tip}").into()
                }
            };
            if refreshed {
                self.book.cache_models(&id, &discovery.models);
            }
            self.controls
                .catalog
                .retain(|model| model.key.provider != id);
            self.controls.catalog.extend(discovery.models);
            if refreshed {
                self.persist_sessions();
            }
        }
    }
}
