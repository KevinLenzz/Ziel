use super::*;

impl Harness {
    pub(crate) fn poll_sessions(&mut self, ctx: &egui::Context) {
        let events = self.controls.jobs.poll();
        self.apply_job_events(events, ctx);
        // Also retries eligibility after a queued edit is saved, without
        // depending on its branch being visible. Only one row per idle branch.
        let ready = self
            .controls
            .queues
            .iter()
            .filter(|(thread, _)| !self.controls.jobs.is_active(**thread))
            .filter_map(|(&thread, queue)| Some((thread, queue.next()?)))
            .collect::<Vec<_>>();
        for (thread, row) in ready {
            self.dispatch_queued(thread, row, ctx);
        }
        self.poll_config(ctx);
        self.poll_discovery();
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_git();
    }

    pub(crate) fn apply_job_events(
        &mut self,
        events: impl IntoIterator<Item = JobEvent>,
        ctx: &egui::Context,
    ) {
        for event in events {
            let thread = event.thread;
            let Some(index) = self.book.owner(thread) else {
                continue;
            };
            let seen = thread == self.active_thread()
                && !self.controls.show_more
                && ctx.input(|input| input.focused);
            let showing = self.book.sessions[index].thread().id == thread;
            let view = if showing {
                &mut self.conversations[index]
            } else {
                self.controls.parked.entry(thread).or_default()
            };
            match event.update {
                JobUpdate::Started => view.task_status = TaskStatus::Working,
                JobUpdate::Token(token) => {
                    view.llm_connection = None;
                    if let Some(pending) = self.controls.pending.get_mut(&thread) {
                        // Keep the full reply: the streaming renderer re-parses this
                        // text every frame to show finished Markdown blocks in place.
                        pending.progress.push_str(&token);
                    }
                }
                JobUpdate::Reasoning(update) => {
                    view.llm_connection = None;
                    if let Some(pending) = self.controls.pending.get_mut(&thread) {
                        pending
                            .reasoning
                            .get_or_insert_with(Default::default)
                            .merge(update);
                    }
                }
                JobUpdate::Sources(sources) => {
                    if let Some(pending) = self.controls.pending.get_mut(&thread) {
                        pending.sources = sources;
                    }
                }
                JobUpdate::Notice(notice) => {
                    if let Some(pending) = self.controls.pending.get_mut(&thread) {
                        pending.notices.push(notice);
                    }
                }
                JobUpdate::Steered(row) => {
                    let saved = self.save_interrupted(thread);
                    if saved
                        && self
                            .controls
                            .queues
                            .get_mut(&thread)
                            .is_some_and(|queue| queue.accept_steer(row))
                    {
                        self.dispatch_queued(thread, row, ctx);
                    } else {
                        self.pause_message_queue(thread);
                    }
                }
                JobUpdate::Finished(result) => {
                    let Some(mut pending) = self.controls.pending.remove(&thread) else {
                        continue;
                    };
                    let title = &self.book.sessions[index].title;
                    let lang = self.book.language;
                    let not_saved = i18n::t(lang, Key::ReplyNotSaved);
                    view.llm_connection = result
                        .as_ref()
                        .err()
                        .filter(|e| e.kind == ErrorKind::Disconnected)
                        .filter(|_| {
                            !pending
                                .notices
                                .iter()
                                .any(|notice| notice.kind == NoticeKind::ReviewFailed)
                        })
                        .map(|_| LlmConnection::Disconnected);
                    if let Some(position) = pending.regenerates {
                        let (message, promote) = finish_regeneration(
                            &mut *self.store,
                            view,
                            thread,
                            position,
                            pending,
                            result,
                            lang,
                        );
                        view.task_status = TaskStatus::Completed {
                            outcome: if message.is_ok() {
                                Outcome::Success
                            } else {
                                Outcome::Failure
                            },
                            seen,
                        };
                        if promote {
                            self.book.invalidate_summary(index, thread);
                            self.persist_state_only();
                        }
                        match message {
                            Ok(()) => {
                                if !seen {
                                    self.status = format!(
                                        "「{}」{}",
                                        self.book.sessions[index].title,
                                        i18n::t(lang, Key::RegeneratedInBackground)
                                    )
                                    .into();
                                }
                            }
                            Err(error) => {
                                self.pause_message_queue(thread);
                                self.status = Notice::Error(error.into());
                            }
                        }
                        continue;
                    }
                    let mut answer = None;
                    let notice = match result {
                        Ok(text) => {
                            let pair = pending.stored(text);
                            match self.store.append(thread, &pair) {
                                Ok(()) => {
                                    if self.book.sessions[index].parent.is_some() {
                                        let cutoff = pair.answer.floor_char_boundary(1800);
                                        answer = Some(pair.answer[..cutoff].to_owned());
                                    }
                                    if view.loaded {
                                        view.append(pair.into());
                                    }
                                    Ok(if seen {
                                        String::new()
                                    } else {
                                        format!("「{title}」后台回复已完成")
                                    })
                                }
                                Err(error) => Err(format!("「{title}」{not_saved}: {error}")),
                            }
                        }
                        Err(error) => {
                            // Progress was already painted in this thread. Keep the
                            // attempt in the transcript, but not as an answer for
                            // context, memory, or the parent of a subagent. Raw
                            // provider diagnostics belong only in the toast.
                            pending.notices.push(ReplyNotice {
                                kind: NoticeKind::ReplyFailed,
                                subject: String::new(),
                                detail: String::new(),
                            });
                            let progress = mem::take(&mut pending.progress);
                            let pair = pending.stored(progress);
                            let failed = i18n::t(lang, Key::RequestFailed);
                            let mut message = format!("「{title}」{failed}: {}", error.message);
                            match self.store.append(thread, &pair) {
                                Ok(()) if view.loaded => view.append(pair.into()),
                                Ok(()) => {} // Read it on the first visit to this branch.
                                Err(error) => {
                                    view.unsaved_failure = Some(pair.into());
                                    message.push_str(&format!("\n{not_saved}: {error}"));
                                }
                            }
                            Err(message)
                        }
                    };
                    view.task_status = TaskStatus::Completed {
                        outcome: if notice.is_ok() {
                            Outcome::Success
                        } else {
                            Outcome::Failure
                        },
                        seen,
                    };
                    match notice {
                        Ok(status) => self.status = status.into(),
                        Err(error) => {
                            self.pause_message_queue(thread);
                            self.restore_failed_prompt(thread, pending.question);
                            self.restore_attachment_files(thread, pending.files);
                            self.status = Notice::Error(error.into());
                        }
                    }
                    if let Some(answer) = answer {
                        match self.book.relay_summary(thread, &answer) {
                            Ok(true) => {
                                self.status = "子代理完成；已向父分支回传摘录摘要".into();
                                self.persist_sessions();
                            }
                            Ok(false) => {}
                            Err(error) => self.status = Notice::Error(error.into()),
                        }
                    }
                }
            }
        }
    }
}
