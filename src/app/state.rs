use super::super::*;

impl Harness {
    #[cfg(test)]
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        Self::with_store(
            ctx,
            Ok(session_store::memory()),
            config_file::ConfigIo::memory(),
        )
    }

    /// Multiplier for all UI text. It comes from the persisted font size, not
    /// from the window layout scale.
    pub(crate) fn font_scale(&self) -> f32 {
        theme::ui_font_scale(self.book.font_size)
    }

    pub(crate) fn open(ctx: &egui::Context) -> Self {
        Self::with_store(
            ctx,
            session_store::open(),
            config_file::ConfigIo::platform(),
        )
    }

    pub(crate) fn with_store(
        ctx: &egui::Context,
        storage: Result<Box<dyn SessionStore>, String>,
        config_io: config_file::ConfigIo,
    ) -> Self {
        let (book, store, status, demo, config, storage_recovery) =
            session_ui::restore(storage, config_io);
        let mut controls = SessionControls::for_book(&book);
        controls.config = config;
        let (approval_tx, approval_rx) = mpsc::channel();
        controls.approval_rx = Some(approval_rx);
        let selected = book.starting_session(3);
        let selected_chats = if book.sessions[selected].is_chat() {
            vec![selected]
        } else {
            Vec::new()
        };
        let conversations = book
            .sessions
            .iter()
            .enumerate()
            .map(|(index, _)| {
                #[cfg(test)]
                let mut view = Conversation::default();
                #[cfg(not(test))]
                let view = Conversation::default();
                #[cfg(test)]
                if demo {
                    if let Some(status) = DEMO_CHAT_TASKS.get(index) {
                        view.task_status = *status;
                    } else if index == CHAT_NAMES.len() {
                        view.llm_connection = Some(LlmConnection::Disconnected);
                    }
                }
                #[cfg(not(test))]
                let _ = (index, demo);
                view
            })
            .collect();
        let fonts = font_definitions();
        #[cfg(not(target_arch = "wasm32"))]
        ctx.set_fonts(fonts.clone());
        #[cfg(target_arch = "wasm32")]
        ctx.set_fonts(fonts);
        let theme_kind = book.theme;
        // The custom painter already uses the active palette. Register the same
        // visuals for egui's light/dark slots so default widgets inherit that
        // palette instead of the OS fallback.
        let visuals = theme::app_visuals_for(theme_kind);
        ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
        ctx.set_visuals_of(egui::Theme::Dark, visuals);
        ctx.set_theme(if theme_kind.dark() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        theme::apply_ui_font_size(ctx, book.font_size);
        let keymap = keymap::Keymap::from_records(&book.keybindings);
        let math_warmup = MathWarmup::new(&book);
        // Toasts keep a fixed shadow for their lifetime, so take the color from
        // the theme that is active when the app opens.
        let toast_shadow = egui::epaint::Shadow {
            offset: [4, 4],
            blur: 0,
            spread: 0,
            color: theme_kind.palette().shadow,
        };
        let mut harness = Self {
            #[cfg(not(target_arch = "wasm32"))]
            fonts,
            #[cfg(not(target_arch = "wasm32"))]
            window_controls: window_controls::WindowControls::default(),
            sidebar_pinned: false,
            sidebar_hovered: false,
            sidebar_motion: SidebarMotion::default(),
            #[cfg(target_arch = "wasm32")]
            web_sidebar_dismissed: false,
            archive_swipe: None,
            textures: HashMap::new(),
            browsers: HashMap::new(),
            terminals: HashMap::new(),
            terminal_drafts: HashMap::new(),
            terminal_settings: None,
            terminal_pane_rects: Vec::new(),
            terminal_context_click: None,
            terminal_menu_fresh: false,
            theme_kind,
            workspace_open: true,
            chats_open: true,
            selected,
            selected_chats,
            book,
            store,
            storage_recovery,
            conversations,
            controls,
            muted: true,
            voice: VoiceInput::Idle,
            panes: PaneTree::conversation(),
            pane_control: pane_control::Control::new({
                let ctx = ctx.clone();
                move || ctx.request_repaint()
            }),
            approval_tx,
            background: crate::workspace::background::Background::new(),
            pane_bounds: Rect::NOTHING,
            pane_resizing: false,
            search: String::new(),
            draft: String::new(),
            draft_focused: false,
            chat_sort: Sort::Time,
            workspace_sort: Sort::Time,
            bookmark_filter: false,
            status,
            image_job: None,
            toasts: egui_notify::Toasts::new()
                .with_anchor(egui_notify::Anchor::BottomRight)
                .with_margin(Vec2::new(18., 18.))
                .with_spacing(8.)
                .with_padding(Vec2::new(12., 9.))
                .with_max_width(460.)
                // Same hard offset block the app uses for its own floating cards.
                .with_shadow(toast_shadow),
            toast_textures: icons::ToastTextures::new(ctx),
            saved_image: None,
            md_cache: CommonMarkCache::default(),
            mermaid: mermaid::MermaidCache::default(),
            favicons: reply_meta::FaviconCache::default(),
            math: std::rc::Rc::new(math::MathCache::default()),
            code: std::rc::Rc::new(code_block::CodeHighlighter::new()),
            markdown_docs: HashMap::new(),
            editor_docs: HashMap::new(),
            script_docs: HashMap::new(),
            prompt_docs: HashMap::new(),
            focus_prompt_editor: None,
            layout_dirty: None,
            pending_view: None,
            pending_dock_closes: Vec::new(),
            keymap,
            focus_composer: false,
            tree_context_click: None,
            math_warmup,
            warmed_thread: None,
        };
        // Restore the last session's saved dock before the first frame so a
        // restart shows the same panes instead of a lone conversation pane.
        harness.load_layout_for(harness.selected);
        #[cfg(not(target_arch = "wasm32"))]
        if crate::secrets::using_memory_fallback() {
            harness.status =
                Notice::Error(i18n::t(harness.book.language, Key::KeyringUnavailable).into());
        }
        harness
    }

    /// Turns queued status text into bottom-right toasts. Text notifications are
    /// transient; a saved image becomes the composer's link instead.
    /// Moves at most one native approval request from the worker channel into
    /// the modal slot. The worker remains blocked on its own response channel.
    pub(crate) fn poll_approvals(&mut self, ctx: &egui::Context) {
        if self.controls.approval.is_some() {
            return;
        }
        let request = self
            .controls
            .approval_rx
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok());
        if let Some(request) = request {
            self.controls.approval = Some(request);
            ctx.request_repaint();
        }
    }

    pub(crate) fn flush_status(&mut self, ctx: &egui::Context) {
        let notice = std::mem::replace(&mut self.status, Notice::Text(Cow::Borrowed("")));
        match notice {
            Notice::Text(text) if !text.is_empty() => {
                let toast = self.toasts.info(text.into_owned());
                toast
                    .closable(true)
                    .duration(std::time::Duration::from_secs(5));
                ctx.request_repaint();
            }
            Notice::Error(text) if !text.is_empty() => {
                let toast = self.toasts.error(text.into_owned());
                toast
                    .closable(true)
                    .duration(std::time::Duration::from_secs(8));
                ctx.request_repaint();
            }
            Notice::StorageUnavailable(text) if !text.is_empty() => {
                let toast = self.toasts.info(text.into_owned());
                toast.closable(true).duration(None);
                if self.storage_recovery.is_some() {
                    toast.action(
                        i18n::t(self.book.language, Key::StorageResetAction),
                        STORAGE_RESET_ACTION,
                    );
                }
                ctx.request_repaint();
            }
            Notice::SavedImage(kind, artifact) => {
                self.saved_image = Some((kind, artifact));
            }
            Notice::Text(_) | Notice::Error(_) | Notice::StorageUnavailable(_) => {}
        }
    }

    /// Opens the destructive-reset confirmation from the storage notification.
    /// Never replaces an unrelated dialog that the user is already editing.
    pub(crate) fn handle_toast_action(&mut self, action: u32, ctx: &egui::Context) {
        if action == STORAGE_RESET_ACTION
            && self.storage_recovery.is_some()
            && self.controls.dialog.is_none()
        {
            self.controls.dialog = Some(session_ui::Dialog::StorageReset);
            ctx.request_repaint();
        }
    }

    /// Deletes invalid session data after explicit confirmation. The app stays
    /// on its memory-backed seed until restart; keeping it running avoids
    /// swapping stores while jobs or transcript writes may still be in flight.
    pub(crate) fn reset_storage(&mut self) {
        let lang = self.book.language;
        let Some(mut recovery) = self.storage_recovery.take() else {
            return;
        };
        match recovery.store.reset() {
            Ok(()) => {
                self.toasts.dismiss_all_toasts();
                self.status = i18n::t(lang, Key::StorageResetDone).into();
            }
            Err(error) => {
                self.storage_recovery = Some(recovery);
                self.status = Notice::Error(
                    format!("{}: {error}", i18n::t(lang, Key::StorageResetFailed)).into(),
                );
            }
        }
    }

    pub(crate) fn handle_shortcuts(&mut self, actions: Vec<Shortcut>, ctx: &egui::Context) {
        let lang = self.book.language;
        let acted = !actions.is_empty();
        for action in actions {
            match action {
                Shortcut::ToggleSidebar => {
                    self.sidebar_pinned = !self.sidebar_pinned;
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.web_sidebar_dismissed = !self.sidebar_pinned;
                    }
                }
                Shortcut::OpenMore => self.controls.show_more = true,
                Shortcut::NewSession => {
                    let session = &self.book.sessions[self.selected];
                    let (workspace, node) = (session.workspace, session.node);
                    match node {
                        Some(node) => self.open_new_session_in_node(workspace, node),
                        None => self.open_new_session(workspace),
                    }
                }
                Shortcut::NewWorkspace => self.open_new_workspace(),
                Shortcut::ClosePane => {
                    if let Some(id) = self.panes.focused_id() {
                        let _ = self.close_pane_tab(id);
                        // Closing is handled before the dock draws but no
                        // pointer event follows the key, so ask for the frame
                        // that shows the tab gone (browser pages included).
                        ctx.request_repaint();
                    }
                }
                Shortcut::SplitRight => self.open_pick_view(Direction::Right),
                Shortcut::SplitDown => self.open_pick_view(Direction::Down),
                Shortcut::OpenTerminal => self.request_view(PaneContent::Terminal),
                Shortcut::OpenFiles => self.request_view(PaneContent::Files),
                Shortcut::OpenDiff => self.request_view(PaneContent::Diff),
                Shortcut::OpenUsage => self.request_view(PaneContent::Usage),
                Shortcut::FocusComposer => self.focus_composer = true,
                Shortcut::Help => self.controls.open_shortcuts(),
            }
        }
        if self.keymap.take_changed() {
            self.book.keybindings = self.keymap.records();
            self.persist_sessions();
            let conflicts = self.keymap.conflicts();
            if !conflicts.is_empty() {
                self.status = i18n::t(lang, Key::ShortcutConflict).into();
            }
            ctx.request_repaint();
        } else if acted {
            ctx.request_repaint();
        }
    }

    pub(crate) fn request_view(&mut self, content: PaneContent) {
        // Git views belong to repository nodes. Chat, direct workspace sessions
        // and plain nodes must not create a Diff pane from shortcuts or menus.
        if matches!(content, PaneContent::Diff) && !self.book.is_repo_session(self.selected) {
            self.status = i18n::t(self.book.language, Key::DiffRepoOnly).into();
            return;
        }
        // A requested pane lives behind the dock. Opening it from 「更多」
        // (adapter/prompt editors, guides) must leave the settings screen, otherwise
        // the tab is created but remains hidden until the user goes back.
        self.controls.show_more = false;
        self.pending_view = Some(content);
    }

    pub(crate) fn advance_archive(&mut self, ctx: &egui::Context, scale: f32) {
        let Some(swipe) = &mut self.archive_swipe else {
            return;
        };
        let (now, pointer, down, released, released_pos, cancelled) = ctx.input(|i| {
            let released_pos = i.events.iter().find_map(|event| match event {
                egui::Event::PointerButton {
                    pos,
                    pressed: false,
                    button,
                    ..
                } if *button == egui::PointerButton::Primary => Some(*pos),
                _ => None,
            });
            let cancelled = !i.focused
                || i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Touch {
                            phase: egui::TouchPhase::Cancel,
                            ..
                        }
                    )
                });
            (
                i.time,
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.button_released(egui::PointerButton::Primary),
                released_pos,
                cancelled,
            )
        });
        if swipe.release.is_none() {
            if let Some(pointer) = pointer.or(released_pos).or_else(|| {
                ctx.input(|input| input.pointer.hover_pos().or(input.pointer.latest_pos()))
            }) {
                swipe.update_offset(pointer, scale);
            }
            if !down || cancelled {
                swipe.finish(now, released && !cancelled);
            }
        }
        if swipe.motion(now).2 {
            let target = swipe
                .release
                .is_some_and(|(_, archive)| archive)
                .then(|| swipe.target.clone());
            self.archive_swipe = None;
            if let Some(target) = target {
                self.complete_archive(&target);
            }
        } else if swipe.release.is_some() {
            ctx.request_repaint();
        }
    }

    pub(crate) fn choose_chat(&mut self, row: usize, additive: bool) {
        if additive {
            if let Some(index) = self.selected_chats.iter().position(|&item| item == row) {
                self.selected_chats.remove(index);
            } else {
                self.selected_chats.push(row);
                self.selected_chats.sort_unstable();
            }
            return;
        }
        self.select_session(row);
        self.selected_chats.clear();
        if self.book.sessions[row].is_chat() {
            self.selected_chats.push(row);
        }
    }

    pub(crate) fn complete_archive(&mut self, target: &ArchiveTarget) {
        let lang = self.book.language;
        match target {
            ArchiveTarget::Sessions(rows) => {
                for &row in rows {
                    self.book.sessions[row].archived = true;
                }
                self.selected_chats.retain(|&row| self.book.is_visible(row));
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self
                        .selected_chats
                        .first()
                        .copied()
                        .or_else(|| self.first_visible_session())
                {
                    self.choose_chat(next, false);
                }
                self.status = i18n::archived_sessions(lang, rows.len()).into();
            }
            ArchiveTarget::Workspace(workspace) => {
                self.book.workspaces[*workspace].archived = true;
                // The selected session may live in the workspace that just
                // disappeared; move to the first still-visible session.
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self.first_visible_session()
                {
                    self.selected_chats.clear();
                    self.choose_chat(next, false);
                }
                self.status = i18n::t(lang, i18n::Key::ArchiveWorkspaceDone).into();
            }
            ArchiveTarget::Node { workspace, node } => {
                if self.book.node(*workspace, Some(*node)).is_none() {
                    return;
                }
                self.book.archive_node(*node);
                self.selected_chats.retain(|&row| self.book.is_visible(row));
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self
                        .selected_chats
                        .first()
                        .copied()
                        .or_else(|| self.first_visible_session())
                {
                    self.choose_chat(next, false);
                }
                self.status = i18n::t(lang, i18n::Key::ArchiveNodeDone).into();
            }
        }
        self.persist_sessions();
    }

    pub(crate) fn first_visible_session(&self) -> Option<usize> {
        self.book
            .sessions
            .iter()
            .enumerate()
            .find_map(|(index, _)| self.book.is_visible(index).then_some(index))
    }
}
