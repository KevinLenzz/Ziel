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

    pub(crate) fn workspace_rows(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        workspace: usize,
        node: Option<u64>,
        query: &str,
    ) {
        for index in 0..self.book.sessions.len() {
            let session = &self.book.sessions[index];
            if session.workspace == workspace
                && session.node == node
                && !session.archived
                && session.title.to_lowercase().contains(query)
            {
                let swipe = self.archive_swipe.as_ref().filter(|swipe| {
                    // A workspace-header drag carries every visible session in
                    // that workspace; a node drag carries only that node's
                    // sessions, preserving the hierarchy visually.
                    swipe.affects_session(index)
                        || swipe.affects_workspace(workspace)
                        || node.is_some_and(|id| swipe.affects_node(workspace, id))
                });
                let outcome = workspace_session_row(
                    ui,
                    art,
                    session,
                    &self.conversations[index],
                    self.selected == index,
                    swipe,
                    self.archive_swipe.is_none(),
                );
                if let Some(start) = outcome.swipe_start {
                    self.archive_swipe = Some(crate::ArchiveSwipe {
                        target: crate::ArchiveTarget::Sessions(vec![index]),
                        start,
                        offset: 0.,
                        release: None,
                    });
                }
                if outcome.clicked {
                    self.choose_chat(index, false);
                }
            }
        }
    }

    pub(crate) fn named_workspace_sections(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        query: &str,
    ) {
        let lang = self.book.language;
        for workspace in CHAT_CONTAINER + 1..self.book.workspaces.len() {
            // Archived workspaces keep their data but disappear from the sidebar;
            // restore them in 「更多 → 归档」.
            if self.book.workspaces[workspace].archived {
                continue;
            }
            let mut open = !self.controls.collapsed_workspaces.contains(&workspace);
            // Flat rows: named workspaces, their nodes and their sessions share
            // the group headers' left edge and hover-outline width instead of
            // nesting an indent.
            let title = &self.book.workspaces[workspace].title;
            let tip = format!("在「{title}」中创建会话");
            let swipe = self
                .archive_swipe
                .as_ref()
                .filter(|swipe| swipe.affects_workspace(workspace));
            let action = sidebar_header(
                ui,
                art,
                title,
                &mut open,
                None,
                crate::HeaderCreate {
                    session: &tip,
                    node: Some(i18n::t(lang, Key::CreateNodeHint)),
                    level: 1,
                },
                Some(crate::HeaderArchive {
                    swipe,
                    can_start: self.archive_swipe.is_none(),
                }),
            );
            if let Some(start) = action.swipe_start {
                self.archive_swipe = Some(crate::ArchiveSwipe {
                    target: crate::ArchiveTarget::Workspace(workspace),
                    start,
                    offset: 0.,
                    release: None,
                });
            }
            if action.create {
                self.open_new_session(workspace);
            }
            if action.create_node {
                self.open_new_node(workspace);
            }
            if open {
                let nodes = self.book.workspaces[workspace].nodes.clone();
                for node in nodes {
                    // Archived nodes keep their sessions and collapse state but
                    // leave the sidebar until restored from 「更多 → 归档」.
                    if self.book.is_node_archived(node.id) {
                        continue;
                    }
                    let has_match = !query.is_empty()
                        && self.book.sessions.iter().any(|session| {
                            session.workspace == workspace
                                && session.node == Some(node.id)
                                && !session.archived
                                && session.title.to_lowercase().contains(query)
                        });
                    if !query.is_empty() && !node.title.to_lowercase().contains(query) && !has_match
                    {
                        continue;
                    }
                    let mut node_open = !self.controls.collapsed_nodes.contains(&node.id);
                    let node_tip =
                        format!("{} · {}", i18n::t(lang, Key::CreateNodeHint), node.title);
                    let swipe = self.archive_swipe.as_ref().filter(|swipe| {
                        swipe.affects_workspace(workspace) || swipe.affects_node(workspace, node.id)
                    });
                    let outcome = crate::node_row(
                        ui,
                        art,
                        &node,
                        &mut node_open,
                        lang,
                        &node_tip,
                        crate::NodeArchive {
                            swipe,
                            can_start: self.archive_swipe.is_none(),
                        },
                    );
                    if let Some(start) = outcome.swipe_start {
                        self.archive_swipe = Some(crate::ArchiveSwipe {
                            target: crate::ArchiveTarget::Node {
                                workspace,
                                node: node.id,
                            },
                            start,
                            offset: 0.,
                            release: None,
                        });
                    }
                    if outcome.create {
                        self.open_new_session_in_node(workspace, node.id);
                    }
                    if node_open {
                        self.controls.collapsed_nodes.remove(&node.id);
                        self.workspace_rows(ui, art, workspace, Some(node.id), query);
                    } else {
                        self.controls.collapsed_nodes.insert(node.id);
                    }
                }
                // Sessions created directly on the workspace stay directly under
                // its header, after the node groups; they never gain Git tools.
                self.workspace_rows(ui, art, workspace, None, query);
            }
            if open {
                self.controls.collapsed_workspaces.remove(&workspace);
            } else {
                self.controls.collapsed_workspaces.insert(workspace);
            }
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

    pub(crate) fn config_menu(&mut self, button: &egui::Response, scale: f32) {
        let lang = self.book.language;
        let session = &mut self.book.sessions[self.selected];
        let before = session.config.clone();
        let config = &mut session.config;
        let catalog = &self.controls.catalog;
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
        if *config != before {
            self.persist_sessions();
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

    /// Attachments waiting on the active thread's composer.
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

    pub(crate) fn submit(
        &mut self,
        (index, id): (usize, u64),
        prompt: &str,
        attachments: &mut Vec<Attachment>,
        regenerates: Option<usize>,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let session = &self.book.sessions[index];
        let permission = session.config.permission;
        if self.controls.jobs.is_active(id) {
            return Err("此分支仍有请求在运行或排队".into());
        }
        let lang = self.book.language;
        let is_demo = session.config.is_local_demo();
        let key = session.config.model.clone();
        let (endpoint, model_label, vision, window) = if is_demo {
            (
                None,
                i18n::t(lang, Key::LocalDemoNoModel).to_owned(),
                None,
                None,
            )
        } else {
            let model = session
                .config
                .selected_model(&self.controls.catalog)
                .ok_or(i18n::t(lang, Key::SelectedModelUnavailable))?;
            let row = self
                .book
                .model_provider(&key.provider)
                .ok_or(i18n::t(lang, Key::SelectedModelUnavailable))?;
            (
                Some(row.endpoint()?),
                model.label.clone(),
                model.capabilities.vision,
                model.capabilities.context_window,
            )
        };
        // The toggle is per session. Only a real model request can call the
        // tool, so the demo provider keeps answering from its canned script.
        // A missing provider is an error rather than a silent no-op: the user
        // asked for search capability.
        let search = Self::conversation_search(
            session.config.web_search_enabled,
            is_demo,
            &self.book.web_providers,
        )?;
        let identity = (!is_demo).then(|| format!("{model_label}运行在一款名叫Ziel的harness"));
        let root = self.workspace_root(index);
        let workspace_root = root.clone();
        // Only native sessions with an explicitly configured directory can scan files.
        if session_worktree::available()
            && endpoint.is_some()
            && let Some(root) = root.as_ref()
            && !self.controls.workspace_context.contains_key(root)
        {
            self.refresh_workspace(root)?;
        }
        let workspace_data = root
            .as_ref()
            .and_then(|root| self.controls.workspace_context.get(root));
        // Attachment text rides inside the current User message, so the normal
        // context budget check sees it and recent history shrinks accordingly.
        // Only the typed prompt and file names are stored in the transcript.
        // A document sent to a file-capable provider is left out of this block
        // and only injected again if that provider rejects it.
        // Demo mode never reads the files; promising otherwise would make the
        // canned echo look like real retrieval.
        let native_files = if is_demo {
            crate::provider_files::NativeFiles::Unsupported
        } else {
            crate::provider_files::route(&key.provider)
        };
        let plan = if is_demo {
            RunAttachments::default()
        } else {
            attachment_flow::build(
                attachments,
                prompt,
                vision,
                attachment_flow::ProviderSettings {
                    image_providers: &self.book.image_providers,
                    active_image: self.book.active_image_provider,
                    doc_providers: &self.book.doc_providers,
                    active_doc: self.book.active_doc_provider,
                    native_files,
                },
            )
        };
        let native_documents = plan.native_document_names();
        let attachment_data = if is_demo {
            String::new()
        } else {
            attachments::context_data_skipping(
                attachments,
                attachments::context_budget(window),
                &native_documents,
            )
        };
        let prompt_for_context = attachments::prompt_with_context(
            &attachment_data,
            prompt,
            self.book.prompts.get(Prompt::FileOnly),
        );
        let manifest = attachments::multimodal_manifest(attachments);
        let prompt_for_context = if manifest.is_empty() {
            prompt_for_context
        } else {
            format!("{manifest}\n\n{prompt_for_context}")
        };
        // Images and unparsed documents travel with the job so a model that
        // cannot accept them can be retried through the configured providers.
        let history = regenerates.map_or(History::Latest, History::Before);
        let mut context = self.book.context_for(
            (index, id, history),
            &mut *self.store,
            &prompt_for_context,
            window,
            workspace_data,
            is_demo,
        )?;
        // Identity is exactly the versioned model name plus the harness it runs in.
        if let Some(identity) = identity {
            context.insert(0, (provider::Role::System, identity));
        }
        let review = self.review_request(index, prompt)?;
        let runtime = RuntimeOptions {
            prompts: self.book.prompts.runtime(),
            review,
        };
        // Snapshot the native workspace capability with the permission tier
        // that was active at send time. Chat sessions have no root; wasm has no
        // local filesystem; regenerations must not gain new side effects.
        let workspace = (!is_demo && regenerates.is_none() && session_worktree::available())
            .then_some(workspace_root)
            .flatten()
            .and_then(|root| crate::workspace_tools::Access::new(root, permission));
        let ctx = ctx.clone();
        self.controls.jobs.submit(
            id,
            endpoint,
            key,
            model_label,
            SendPlan {
                messages: context,
                search,
                attachments: plan,
                // The live conversation pane would expose the excluded suffix
                // (and other panes have live side effects). Regeneration is
                // a scoped replay, not a request to restore or manipulate panes.
                pane_control: (!is_demo && regenerates.is_none())
                    .then(|| self.pane_control.clone()),
                // Native-only CLI bridge; captured now so a queued send keeps the
                // binary that was enabled when it was authorized.
                desktop: (!is_demo && regenerates.is_none())
                    .then(|| crate::desktop::access(&self.book.desktop))
                    .flatten(),
                workspace,
                runtime,
            },
            move || ctx.request_repaint(),
        )?;
        let demo_attachments = is_demo && !attachments.is_empty();
        self.controls.pending.insert(
            id,
            Pending {
                question: prompt.into(),
                regenerates,
                attachments: attachments
                    .iter()
                    .map(|attachment| attachment.name.clone())
                    .collect(),
                files: mem::take(attachments),
                sources: Vec::new(),
                notices: Vec::new(),
                progress: String::new(),
                reasoning: None,
            },
        );
        let view = if self.book.sessions[index].thread().id == id {
            &mut self.conversations[index]
        } else {
            self.controls.parked.entry(id).or_default()
        };
        if regenerates.is_none() {
            view.unsaved_failure = None;
            view.follow_bottom();
        }
        view.task_status = TaskStatus::Queued;
        view.llm_connection = (!is_demo
            && view.llm_connection == Some(LlmConnection::Disconnected))
        .then_some(LlmConnection::Reconnecting);
        if demo_attachments {
            self.status =
                Notice::Text(i18n::t(self.book.language, Key::AttachmentDemoIgnored).into());
        }
        self.persist_sessions();
        Ok(())
    }

    /// A reviewer is deliberately a saved, exact route, not a model guess or
    /// implicit fallback. Resolve it at send time, then snapshot its endpoint.
    pub(crate) fn review_request(
        &self,
        index: usize,
        question: &str,
    ) -> Result<Option<ReviewRequest>, String> {
        let config = &self.book.sessions[index].config;
        let Some(key) = &config.review_model else {
            return Ok(None);
        };
        let lang = self.book.language;
        let unavailable = || i18n::t(lang, Key::ReviewUnavailable).to_owned();
        if config.is_local_demo() {
            return Err(unavailable());
        }
        let model = config
            .selected_review_model(&self.controls.catalog)
            .ok_or_else(unavailable)?;
        let endpoint = self
            .book
            .model_provider(&key.provider)
            .ok_or_else(unavailable)?
            .endpoint()?;
        ReviewRequest::authorized(
            key,
            &endpoint,
            model,
            ReviewPresentation {
                guidance: self.book.prompts.get(Prompt::Review).to_owned(),
                heading: format!("{} · {}", i18n::t(lang, Key::ReviewHeading), model.label),
                question: question.to_owned(),
            },
        )
        .map(Some)
        .ok_or_else(unavailable)
    }

    pub(crate) fn restore_failed_prompt(&mut self, thread: u64, question: String) {
        if self.active_thread() == thread && self.draft.is_empty() {
            self.draft = question;
        } else if self.active_thread() != thread {
            self.controls.drafts.entry(thread).or_insert(question);
        }
    }

    /// Puts files from a stopped or failed request back into the composer.
    /// Appends instead of replacing: the user may have attached new files while
    /// the request was running, and those must survive the failure too.
    pub(crate) fn restore_attachment_files(&mut self, thread: u64, files: Vec<Attachment>) {
        let mut list = self
            .controls
            .attachments
            .remove(&thread)
            .unwrap_or_default();
        for file in files {
            if list.len() >= attachments::MAX_FILES {
                break;
            }
            if list
                .iter()
                .any(|item| item.name == file.name && item.bytes == file.bytes)
            {
                continue;
            }
            list.push(file);
        }
        if !list.is_empty() {
            self.controls.attachments.insert(thread, list);
        }
    }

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
                if recording.elapsed() >= voice::MAX_RECORDING {
                    let receiver = recording.stop(ctx);
                    self.status = i18n::t(lang, Key::VoiceMicTooLong).into();
                    VoiceInput::Stopping { thread, receiver }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    VoiceInput::Recording { thread, recording }
                }
            }
            VoiceInput::Stopping { thread, receiver } => match receiver.try_recv() {
                Ok(Ok(clip)) => match voice::active_provider(&self.book.voice_providers) {
                    Some(provider) => {
                        let provider = provider.clone();
                        let language = self.book.voice_language.clone();
                        let receiver = voice::spawn(ctx, provider, clip, language);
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
            VoiceInput::Idle => match voice::active_provider(&self.book.voice_providers) {
                None => {
                    self.status = Notice::Error(i18n::t(lang, Key::VoiceMicNoProvider).into());
                    VoiceInput::Idle
                }
                Some(provider) => match voice::check_configuration(provider) {
                    Ok(()) => {
                        let thread = self.book.sessions[self.selected].thread().id;
                        let recording = voice::Recording::start(ctx);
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
