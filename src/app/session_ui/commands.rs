use super::*;

impl Harness {
    pub(crate) fn persist_sessions(&mut self) {
        self.persist_state_only();
        if let Err(error) = self.controls.config.sync_from_book(&self.book) {
            self.controls.config.error = Some(error);
        }
    }

    /// Persists the session/structure metadata without rewriting the TOML
    /// mirror. Used when the TOML itself was just applied or hot-reloaded, so
    /// user formatting/comments in the file are preserved.
    pub(crate) fn persist_state_only(&mut self) {
        if let Err(error) = self.book.save(&mut *self.store) {
            let label = i18n::t(self.book.language, Key::SettingsNotSaved);
            self.status = Notice::Error(format!("{label}: {error}").into());
        }
    }

    pub(crate) fn active_thread(&self) -> u64 {
        self.book.sessions[self.selected].thread().id
    }

    pub(crate) fn select_session(&mut self, index: usize) {
        if index != self.selected {
            // The dock belongs to the session that is leaving: save it before
            // swapping in the target session's saved arrangement.
            self.save_active_layout();
            self.release_dock_runtimes();
            self.park_draft();
            self.selected = index;
            self.load_layout_for(index);
            self.restore_draft();
        }
        self.conversations[index].task_status.review();
        if self.book.last_session != Some(index) {
            self.book.last_session = Some(index);
            self.persist_sessions();
        }
    }

    pub(crate) fn park_draft(&mut self) {
        if !self.draft.is_empty() {
            self.controls
                .drafts
                .insert(self.active_thread(), mem::take(&mut self.draft));
        }
    }

    pub(crate) fn restore_draft(&mut self) {
        self.draft = self
            .controls
            .drafts
            .remove(&self.active_thread())
            .unwrap_or_default();
    }

    pub(crate) fn switch_view(&mut self, old: u64) {
        let new = self.active_thread();
        let view = self.controls.parked.remove(&new).unwrap_or_default();
        self.controls.parked.insert(
            old,
            mem::replace(&mut self.conversations[self.selected], view),
        );
        self.restore_draft();
        self.conversations[self.selected].task_status.review();
    }

    pub(crate) fn ensure_history(&mut self) {
        let view = &mut self.conversations[self.selected];
        if view.loaded {
            return;
        }
        let thread = self.book.sessions[self.selected].thread().id;
        let result = self.store.len(thread).and_then(|end| {
            self.store
                .page(thread, end, PAGE_SIZE)
                .map(|page| (end - page.len(), page))
        });
        match result {
            Ok((start, page)) => view.load_latest(start, page),
            Err(error) => {
                view.loaded = true; // Don't retry a damaged store every frame.
                self.status = format!("无法加载历史：{error}").into();
            }
        }
    }

    pub(crate) fn load_earlier(&mut self, index: usize) {
        let thread = self.book.sessions[index].thread().id;
        let view = &mut self.conversations[index];
        if view.first == 0 {
            return;
        }
        match self.store.page(thread, view.first, PAGE_SIZE) {
            Ok(page) if !page.is_empty() => view.prepend(page),
            Ok(_) => self.status = "未能读取更早的历史".into(),
            Err(error) => self.status = format!("历史加载失败：{error}").into(),
        }
    }

    pub(crate) fn save_pair(&mut self, index: usize, visible: usize) {
        let view = &self.conversations[index];
        let Some(pair) = view.pairs.get(visible) else {
            return;
        };
        let id = self.book.sessions[index].thread().id;
        let position = view.first + visible;
        match self.store.replace(id, position, &pair.stored()) {
            Ok(()) => {
                self.book.sessions[index]
                    .thread_mut()
                    .set_bookmark(position, pair.bookmarked);
                self.book.invalidate_summary(index, id);
                self.persist_sessions();
            }
            Err(error) => self.status = format!("编辑未保存：{error}").into(),
        }
    }

    pub(crate) fn remember_pair(&mut self, index: usize, visible: usize) {
        let view = &self.conversations[index];
        let Some(pair) = view.pairs.get(visible) else {
            return;
        };
        let thread = self.book.sessions[index].thread().id;
        if self.book.remember(
            MemoryRef {
                thread,
                index: view.first + visible,
            },
            &pair.stored(),
        ) {
            self.status = "已加入 User 记忆".into();
            self.persist_sessions();
        } else {
            self.status = "这对问答已加入 User 记忆，或没有回答可保存".into();
        }
    }

    pub(crate) fn open_new_session(&mut self, workspace: usize) {
        self.controls.dialog = Some(Dialog::NewSession {
            workspace,
            node: None,
            title: String::new(),
        });
    }

    pub(crate) fn open_new_session_in_node(&mut self, workspace: usize, node: u64) {
        if self.book.node(workspace, Some(node)).is_none() {
            return;
        }
        self.controls.dialog = Some(Dialog::NewSession {
            workspace,
            node: Some(node),
            title: String::new(),
        });
    }

    pub(crate) fn open_new_node(&mut self, workspace: usize) {
        if workspace == CHAT_CONTAINER || workspace >= self.book.workspaces.len() {
            return;
        }
        self.controls.dialog = Some(Dialog::NewNode(NodeDraft::new(workspace)));
    }

    pub(crate) fn open_pick_view(&mut self, direction: crate::panes::Direction) {
        self.controls.dialog = Some(Dialog::PickView { direction });
    }

    pub(crate) fn open_new_workspace(&mut self) {
        self.controls.dialog = Some(Dialog::NewWorkspace {
            title: String::new(),
            path: String::new(),
            error: None,
        });
    }

    /// Shared manual-compaction action for the composer button and `/compact`.
    /// It refuses while the branch is generating so it never races transcript
    /// appends or makes the in-flight context look compacted when it is not.
    pub(crate) fn compact_context(&mut self) -> bool {
        let thread = self.active_thread();
        if self.controls.jobs.is_active(thread) {
            self.status = "当前分支正在生成，完成后再压缩上下文".into();
            return false;
        }
        match self.book.compact(self.selected, &mut *self.store) {
            Ok(true) => {
                self.status = "已压缩较早历史；最近对话保留原文，完整历史不变".into();
                self.persist_sessions();
                true
            }
            Ok(false) => {
                self.status = "还没有更早的历史可压缩".into();
                false
            }
            Err(error) => {
                self.status = error.into();
                false
            }
        }
    }

    /// Applies a model switch and, when the new model has a smaller advertised
    /// context window, compacts older turns before the next send. An active job
    /// already has its context snapshot; defer that compaction to the next
    /// request instead of mutating the transcript summary under it.
    pub(crate) fn after_model_switch(
        &mut self,
        index: usize,
        old_window: Option<u32>,
        new_window: Option<u32>,
    ) {
        let Some(new_window) = new_window else {
            return;
        };
        let Some(old_window) = old_window else {
            return;
        };
        if new_window >= old_window {
            return;
        }
        let thread = self.book.sessions[index].thread().id;
        if self.controls.jobs.is_active(thread) {
            self.status =
                "模型已切换；当前回复结束后，下一轮会按新上下文窗口自动压缩较早历史".into();
            return;
        }
        match self
            .book
            .compact_for_window(index, &mut *self.store, Some(new_window))
        {
            Ok(true) => {
                self.status = "模型已切换，并已按新上下文窗口压缩较早历史；最近对话保留原文".into();
                self.persist_sessions();
            }
            Ok(false) => {
                self.status = "模型已切换；现有历史无需压缩".into();
                self.persist_sessions();
            }
            Err(error) => self.status = error.into(),
        }
    }

    pub(crate) fn config_menu(&mut self, button: &egui::Response, scale: f32) {
        let lang = self.book.language;
        let selected = self.selected;
        let session = &mut self.book.sessions[selected];
        let before = session.config.clone();
        let config = &mut session.config;
        let catalog = &self.controls.catalog;
        let old_window = before
            .selected_model(catalog)
            .and_then(|model| model.capabilities.context_window);
        show_menu(button, scale, |ui| {
            ui.menu_button("模型", |ui| {
                ai_config::model_submenu(ui, config, catalog, lang)
            });
            ui.menu_button("思考强度", |ui| {
                ai_config::thinking_submenu(ui, config, catalog)
            });
            let thinking_available = config
                .thinking_levels(catalog)
                .is_some_and(|options| !options.is_empty());
            let mode = if config.thinking_on { "开" } else { "关" };
            if ui
                .add_enabled(
                    thinking_available,
                    egui::Button::new(format!("思考模式：{mode}")),
                )
                .clicked()
            {
                config.thinking_on = !config.thinking_on;
            }
            ui.menu_button("权限", |ui| {
                ai_config::permission_submenu(ui, config, lang)
            });
            let search = i18n::t(
                lang,
                if config.web_search_enabled {
                    Key::ConfigOn
                } else {
                    Key::ConfigOff
                },
            );
            if ui
                .button(format!("{}：{search}", i18n::t(lang, Key::ConfigWebSearch)))
                .on_hover_text(i18n::t(lang, Key::ConfigWebSearchHint))
                .clicked()
            {
                config.web_search_enabled = !config.web_search_enabled;
            }
        });
        if session.parent.is_some() {
            // A child may narrow its policy but cannot promote itself through its UI.
            config.permission = before.permission.delegated(config.permission);
        }
        let model_changed = config.model != before.model;
        let new_window = config
            .selected_model(catalog)
            .and_then(|model| model.capabilities.context_window);
        if *config != before {
            self.persist_sessions();
        }
        if model_changed {
            self.after_model_switch(selected, old_window, new_window);
        }
    }

    pub(crate) fn send_tip(&self) -> &'static str {
        if self.should_enqueue(self.active_thread()) {
            i18n::t(self.book.language, Key::QueueInsteadOfSend)
        } else if self.book.sessions[self.selected].config.is_local_demo() {
            "发送（本地演示）"
        } else {
            "发送给所选模型端点"
        }
    }

    pub(crate) fn should_enqueue(&self, thread: u64) -> bool {
        self.controls.jobs.is_active(thread)
            || self
                .controls
                .queues
                .get(&thread)
                .is_some_and(|queue| !queue.is_empty())
    }

    pub(crate) fn draft_attachment_count(&self) -> usize {
        let thread = self.book.sessions[self.selected].thread().id;
        self.controls.attachments.get(&thread).map_or(0, Vec::len)
    }

    /// Builds the per-send search tool configuration. Kept separate from
    /// [`Self::submit`] so the toggle, demo-mode and provider-selection rules
    /// are testable without a network or a live job queue. The query comes from
    /// the model at tool-call time, not from the harness or the user message.
    pub(crate) fn conversation_search(
        enabled: bool,
        is_demo: bool,
        providers: &[crate::websearch::WebProvider],
    ) -> Result<Option<SearchRequest>, String> {
        if !enabled || is_demo {
            return Ok(None);
        }
        let provider = crate::websearch::conversation_search_provider(providers)
            .ok_or("联网搜索已开启，但没有搜索提供方；请在「更多 → 联网」添加")?
            .clone();
        Ok(Some(SearchRequest { provider }))
    }

    pub(crate) fn regenerate(
        &mut self,
        index: usize,
        visible: usize,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let lang = self.book.language;
        let thread = self.book.sessions[index].thread().id;
        if self.should_enqueue(thread) {
            return Err(i18n::t(lang, Key::RegenerateBusy).into());
        }
        if self.book.sessions[index].config.is_local_demo() {
            return Err(i18n::t(lang, Key::RegenerateRealModel).into());
        }
        let view = &self.conversations[index];
        let Some(pair) = view.pairs.get(visible) else {
            return Err(i18n::t(lang, Key::RegenerateTargetChanged).into());
        };
        // The transcript keeps names only. Neither read a same-named file
        // from disk nor silently attach the files in the current draft.
        if !pair.attachments.is_empty() {
            return Err(i18n::t(lang, Key::RegenerateMissingAttachments).into());
        }
        if pair.question.trim().is_empty() {
            return Err(i18n::t(lang, Key::RegenerateMissingQuestion).into());
        }
        let position = view.first + visible;
        let question = pair.question.clone();
        self.submit(
            (index, thread),
            &question,
            &mut Vec::new(),
            Some(position),
            ctx,
        )
    }

    pub(crate) fn stop_pending(&mut self, index: usize, thread: u64, ctx: &egui::Context) {
        if !self.controls.jobs.cancel(thread) {
            return;
        }
        self.pause_message_queue(thread);
        self.conversations[index].task_status = TaskStatus::Stopped;
        if self
            .controls
            .pending
            .get(&thread)
            .is_some_and(|pending| pending.regenerates.is_some())
        {
            if self.save_interrupted(thread) {
                self.status = i18n::t(self.book.language, Key::RegenerationInterrupted).into();
            }
        } else {
            if let Some(pending) = self.controls.pending.remove(&thread) {
                self.restore_failed_prompt(thread, pending.question);
                self.restore_attachment_files(thread, pending.files);
            }
            self.status = "已停止接收；端点上的请求可能仍在结束中".into();
        }
        ctx.request_repaint();
    }
}

mod events;
mod rows;
mod send;
mod submit;
mod voice;
