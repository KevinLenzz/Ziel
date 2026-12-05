use super::*;

impl Harness {
    pub(crate) fn send_draft(&mut self, ctx: &egui::Context) {
        // Explicit composer command only stages a request. The settings view
        // discloses that sending it includes the complete TOML, including keys.
        let draft = self.draft.trim();
        let config_request = if draft == "/config" {
            Some("")
        } else {
            draft
                .split_once(char::is_whitespace)
                .filter(|(command, _)| *command == "/config")
                .map(|(_, request)| request.trim())
        };
        if let Some(request) = config_request {
            if self.stage_config_request(request.to_owned()) {
                self.draft.clear();
            }
            ctx.request_repaint();
            return;
        }
        let mut prompt = mem::take(&mut self.draft);
        let thread = self.active_thread();
        // Ownership moves to the outbox or pending job only on success.
        let mut files = self
            .controls
            .attachments
            .remove(&thread)
            .unwrap_or_default();
        if prompt.trim().is_empty() && files.is_empty() {
            self.draft = prompt;
            return;
        }
        let error = if self.should_enqueue(thread) {
            match self
                .controls
                .queues
                .entry(thread)
                .or_default()
                .push(prompt, files)
            {
                Ok(()) => {
                    ctx.request_repaint();
                    return;
                }
                Err(row) => {
                    prompt = row.text;
                    files = row.files;
                    i18n::t(self.book.language, Key::QueueFull).to_owned()
                }
            }
        } else {
            match self.submit((self.selected, thread), &prompt, &mut files, None, ctx) {
                Ok(()) => return,
                Err(error) => error,
            }
        };
        self.draft = prompt;
        if !files.is_empty() {
            self.controls.attachments.insert(thread, files);
        }
        self.status = Notice::Error(error.into());
    }

    pub(crate) fn queue_height(&self, art: &Art<'_>, height: f32) -> f32 {
        self.controls
            .queues
            .get(&self.active_thread())
            .filter(|queue| !queue.is_empty())
            .map_or(0., |queue| {
                queue_ui::preferred_height(queue, art).min(height * 0.32)
            })
    }

    pub(crate) fn show_message_queue(&mut self, ui: &mut egui::Ui, art: &Art<'_>, height: f32) {
        let thread = self.active_thread();
        let lang = self.book.language;
        let action = self
            .controls
            .queues
            .get_mut(&thread)
            .and_then(|queue| queue_ui::show(ui, queue, thread, art, lang, height));
        if let Some(action) = action {
            self.apply_queue_action(thread, action, ui.ctx());
        }
    }

    pub(crate) fn apply_queue_action(
        &mut self,
        thread: u64,
        action: queue_ui::Action,
        ctx: &egui::Context,
    ) {
        let lang = self.book.language;
        let idle = !self.controls.jobs.is_active(thread);
        let mut invalid_edit = false;
        let mut send_now = None;
        if let Some(queue) = self.controls.queues.get_mut(&thread) {
            match action {
                queue_ui::Action::Clear => queue.clear(),
                queue_ui::Action::Remove(row) => {
                    queue.remove(row);
                    if idle && !queue.is_empty() {
                        queue.pause();
                    }
                }
                queue_ui::Action::Edit(row) => queue.begin_edit(row),
                queue_ui::Action::Save => invalid_edit = !queue.save_edit(),
                queue_ui::Action::Cancel => {
                    queue.edit = None;
                    if idle {
                        queue.pause();
                    }
                }
                queue_ui::Action::Steer(row) => queue.toggle_steer(row),
                queue_ui::Action::SendNow(row) => {
                    if queue.can_send(row) {
                        send_now = Some(row);
                    }
                }
            }
        }
        if invalid_edit {
            self.status = Notice::Error(i18n::t(lang, Key::QueueEditInvalid).into());
        }
        if let Some(row) = send_now {
            // Cancel isolates late events in the old mailbox; the partial reply
            // is stored before the next request exists.
            if self.controls.jobs.cancel(thread) && !self.save_interrupted(thread) {
                self.pause_message_queue(thread);
                return;
            }
            if self.controls.jobs.is_active(thread) {
                // The worker still occupies the branch slot while unwinding.
                // Keep this row first in line instead of failing the request.
                if let Some(queue) = self.controls.queues.get_mut(&thread) {
                    queue.steer = Some(row);
                    queue.paused = false;
                }
                ctx.request_repaint();
                return;
            }
            self.dispatch_queued(thread, row, ctx);
            return;
        }
        self.sync_steer(thread);
        ctx.request_repaint();
    }

    pub(crate) fn sync_steer(&mut self, thread: u64) {
        let row = self
            .controls
            .queues
            .get(&thread)
            .filter(|queue| !queue.paused)
            .and_then(|queue| queue.steer);
        self.controls.jobs.steer(thread, row);
    }

    pub(crate) fn pause_message_queue(&mut self, thread: u64) {
        if let Some(queue) = self.controls.queues.get_mut(&thread) {
            queue.pause();
        }
        self.sync_steer(thread);
    }

    /// Submit only after the preceding turn is stored. A synchronous failure
    /// restores the exact row, so changing settings can make a retry possible.
    pub(crate) fn dispatch_queued(&mut self, thread: u64, id: u64, ctx: &egui::Context) {
        // A branch can disappear while its queue is paused; drop the orphan
        // instead of retrying it every frame.
        let Some(index) = self.book.owner(thread) else {
            self.controls.queues.remove(&thread);
            return;
        };
        let Some((position, mut row)) = self
            .controls
            .queues
            .get_mut(&thread)
            .and_then(|queue| queue.take(id))
        else {
            return;
        };
        let result = self.submit((index, thread), &row.text, &mut row.files, None, ctx);
        let mut failure = None;
        if let Some(queue) = self.controls.queues.get_mut(&thread) {
            match result {
                Ok(()) => {
                    queue.sent(id);
                    queue.paused = false;
                }
                Err(error) => {
                    queue.restore(position, row);
                    failure = Some(error);
                }
            }
        }
        if let Some(error) = failure {
            self.status = Notice::Error(error.into());
        }
        self.sync_steer(thread);
    }

    /// Preserve visible output, not the interruption notice, as assistant
    /// history. An interrupted child must never relay a successful summary.
    pub(crate) fn save_interrupted(&mut self, thread: u64) -> bool {
        let Some(index) = self.book.owner(thread) else {
            return false;
        };
        let showing = self.book.sessions[index].thread().id == thread;
        let view = if showing {
            &mut self.conversations[index]
        } else {
            self.controls.parked.entry(thread).or_default()
        };
        view.task_status = TaskStatus::Stopped;
        view.llm_connection = None;
        let loaded = view.loaded;
        let Some(mut pending) = self.controls.pending.remove(&thread) else {
            return false;
        };
        if let Some(position) = pending.regenerates {
            pending.notices.push(ReplyNotice {
                kind: NoticeKind::RegenerationInterrupted,
                subject: String::new(),
                detail: String::new(),
            });
            if pending.progress.is_empty() && pending.reasoning.is_none() {
                return true;
            }
            let progress = mem::take(&mut pending.progress);
            match save_regenerated_reply(
                &mut *self.store,
                thread,
                position,
                &mut pending,
                progress,
                false,
                self.book.language,
            ) {
                Ok((saved, _)) => {
                    view.update_regeneration(position, saved, true);
                    return true;
                }
                Err(error) => {
                    self.status = Notice::Error(error.into());
                    return false;
                }
            }
        }
        pending.notices.push(ReplyNotice {
            kind: NoticeKind::ReplyInterrupted,
            subject: String::new(),
            detail: String::new(),
        });
        let progress = mem::take(&mut pending.progress);
        let pair = pending.stored(progress);
        match self.store.append(thread, &pair) {
            Ok(()) => {
                if loaded {
                    if showing {
                        self.conversations[index].append(pair.into());
                    } else if let Some(view) = self.controls.parked.get_mut(&thread) {
                        view.append(pair.into());
                    }
                }
                true
            }
            Err(error) => {
                self.restore_failed_prompt(thread, pending.question);
                self.restore_attachment_files(thread, pending.files);
                self.status = Notice::Error(error.into());
                false
            }
        }
    }
}
