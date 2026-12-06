use super::*;

impl Harness {
    /// Editable TOML settings plus the AI assistant. The file/storage is the
    /// shared source for every configuration surface; buttons here apply the
    /// same validated path used by external hot reload.
    pub(crate) fn config_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        let session = &self.book.sessions[self.selected];
        let real_model = !session.config.is_local_demo();
        let model_label = session
            .config
            .selected_model(&self.controls.catalog)
            .map(|model| model.label.clone());
        let mut reload = false;
        let mut save = false;
        let mut load_external = false;
        let mut send_ai = false;
        let mut stop_ai = false;
        let mut apply_ai = false;
        {
            let state = &mut self.controls.config;
            ui.heading(i18n::t(lang, Key::ConfigTitle));
            ui.label(i18n::t(lang, Key::ConfigHint));
            #[cfg(not(target_arch = "wasm32"))]
            if crate::secrets::contains_memory_reference(&state.editor) {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    i18n::t(lang, Key::KeyringUnavailable),
                );
            }
            ui.weak(format!(
                "{}: {}",
                i18n::t(lang, Key::ConfigStorage),
                state.io.label()
            ));
            ui.horizontal_wrapped(|ui| {
                if ui.button(i18n::t(lang, Key::ConfigReload)).clicked() {
                    reload = true;
                }
                if ui.button(i18n::t(lang, Key::ConfigSave)).clicked() {
                    save = true;
                }
                if state.dirty() {
                    ui.weak(i18n::t(lang, Key::EditorUnsaved));
                }
            });
            if state.pending_external.is_some() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    i18n::t(lang, Key::ConfigConflict),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button(i18n::t(lang, Key::ConfigLoadExternal)).clicked() {
                        load_external = true;
                    }
                    if ui.button(i18n::t(lang, Key::ConfigKeepMine)).clicked() {
                        save = true;
                    }
                });
            }
            if let Some(error) = &state.error {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
            if let Some(notice) = &state.notice {
                ui.weak(notice);
            }
            let editor = egui::ScrollArea::vertical()
                .id_salt("config-editor-scroll")
                .max_height(360.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let editor = ui.add(
                        egui::TextEdit::multiline(&mut state.editor)
                            .code_editor()
                            .desired_rows(12)
                            .desired_width(f32::INFINITY),
                    );
                    let editor = editor.accessible_name(i18n::t(lang, Key::ConfigTitle));
                    clipboard::edit_menu(&editor, scale);
                });
            let _ = editor;

            ui.separator();
            ui.heading(i18n::t(lang, Key::ConfigAiTitle));
            ui.label(i18n::t(lang, Key::ConfigAiHint));
            ui.label(format!(
                "{}: {}",
                i18n::t(lang, Key::ConfigAiModel),
                model_label
                    .as_deref()
                    .unwrap_or(i18n::t(lang, Key::LocalDemoNoModel))
            ));
            if !real_model || model_label.is_none() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    i18n::t(lang, Key::ConfigAiNoModel),
                );
            }
            labeled_input(ui, i18n::t(lang, Key::ConfigAiRequest), |ui, label_id| {
                let request = ui.add(
                    egui::TextEdit::multiline(&mut state.ai_request)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text(i18n::t(lang, Key::ConfigAiRequestHint)),
                );
                let request = request.labelled_by(label_id);
                clipboard::edit_menu(&request, scale);
            });
            let running = state.ai.as_ref().is_some_and(|ai| !ai.done);
            let can_send = real_model
                && model_label.is_some()
                && !running
                && !state.ai_request.trim().is_empty();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        can_send,
                        egui::Button::new(i18n::t(lang, Key::ConfigAiSend)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    send_ai = true;
                }
                if running && ui.button(i18n::t(lang, Key::ConfigAiStop)).clicked() {
                    stop_ai = true;
                }
                if !running
                    && state
                        .ai
                        .as_ref()
                        .is_some_and(|ai| ai.done && ai.handled && ai.error.is_none())
                    && ui.button(i18n::t(lang, Key::ConfigAiApply)).clicked()
                {
                    apply_ai = true;
                }
            });
            if let Some(ai) = &state.ai {
                if !ai.done {
                    ui.weak(i18n::t(lang, Key::ConfigAiRunning));
                }
                if let Some(error) = &ai.error {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("{}: {error}", i18n::t(lang, Key::ConfigAiFailed)),
                    );
                }
                if !ai.output.is_empty() {
                    egui::CollapsingHeader::new(i18n::t(lang, Key::ConfigAiOutput))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("config-ai-output")
                                .max_height(160.)
                                .show(ui, |ui| {
                                    ui.monospace(&ai.output);
                                });
                        });
                }
            }
        }
        if reload {
            self.reload_config_from_store(ui.ctx());
        }
        if save || apply_ai {
            self.save_config_from_editor(ui.ctx());
        }
        if load_external && let Some(text) = self.controls.config.pending_external.take() {
            self.apply_external_config(text, ui.ctx());
        }
        if stop_ai {
            if let Some(ai) = &mut self.controls.config.ai {
                ai.cancel();
            }
            ui.ctx().request_repaint();
        }
        if send_ai {
            self.start_config_ai(ui.ctx());
        }
    }

    pub(crate) fn stage_config_request(&mut self, request: String) -> bool {
        if self.controls.config.ai.as_ref().is_some_and(|ai| !ai.done) {
            self.status =
                Notice::Error(i18n::t(self.book.language, Key::ConfigAskInProgress).into());
            return false;
        }
        self.controls.config.ai_request = request;
        self.controls.tab = Tab::Config;
        self.controls.show_more = true;
        true
    }

    pub(crate) fn orchestration_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::TabOrchestration));
        ui.label(i18n::t(lang, Key::OrchestrationHint));
        ui.monospace("review_model = { provider = \"…\", model = \"…\" }");
        if ui
            .button(i18n::t(lang, Key::OrchestrationAsk))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.stage_config_request(i18n::t(lang, Key::OrchestrationExample).into());
        }
        ui.separator();
        // Per-session command policy. These settings are snapshotted when a
        // message is sent, so editing them never changes an in-flight run.
        let selected = self.selected;
        let before = self.book.sessions[selected].config.clone();
        let mut sandbox = before.sandbox;
        let mut approval = before.approval;
        ui.heading("命令安全");
        ui.label("这些设置只影响本地 shell 工具；浏览器版没有本地进程，仍会共享配置和规则解析。");
        labeled_row(ui, button_row_height(ui), |ui| {
            ui.label("沙箱");
            for mode in [
                crate::capabilities::policy::SandboxMode::Off,
                crate::capabilities::policy::SandboxMode::WorkspaceWrite,
                crate::capabilities::policy::SandboxMode::ReadOnly,
            ] {
                ui.selectable_value(&mut sandbox, mode, mode.label());
            }
        });
        labeled_row(ui, button_row_height(ui), |ui| {
            ui.label("审批");
            for mode in [
                crate::capabilities::policy::ApprovalPolicy::Never,
                crate::capabilities::policy::ApprovalPolicy::OnRequest,
            ] {
                ui.selectable_value(&mut approval, mode, mode.label());
            }
        });
        if sandbox != before.sandbox || approval != before.approval {
            let config = &mut self.book.sessions[selected].config;
            config.sandbox = sandbox;
            config.approval = approval;
            self.persist_sessions();
        }
        if self.controls.policy_session != Some(selected) {
            self.controls.policy_session = Some(selected);
            self.controls.policy_rules = before
                .exec_rules
                .iter()
                .map(|rule| {
                    let action = match rule.action {
                        crate::capabilities::policy::RuleAction::Allow => "allow",
                        crate::capabilities::policy::RuleAction::Ask => "ask",
                        crate::capabilities::policy::RuleAction::Deny => "deny",
                    };
                    format!("{action}: {}", rule.prefix)
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        ui.label("命令规则（最长前缀优先；每行 `allow: 前缀`、`ask: 前缀` 或 `deny: 前缀`）");
        let rules = ui.add(
            egui::TextEdit::multiline(&mut self.controls.policy_rules)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("allow: cargo test\nask: git push\ndeny: rm -rf /"),
        );
        let rules = rules.accessible_name("命令规则");
        clipboard::edit_menu(&rules, scale);
        if ui.button("保存命令规则").clicked() {
            let mut parsed = Vec::new();
            let mut error = None;
            for line in self.controls.policy_rules.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((action, prefix)) = line.split_once(':') else {
                    error = Some(format!("规则缺少冒号：{line}"));
                    break;
                };
                let action = match action.trim().to_ascii_lowercase().as_str() {
                    "allow" => crate::capabilities::policy::RuleAction::Allow,
                    "ask" => crate::capabilities::policy::RuleAction::Ask,
                    "deny" => crate::capabilities::policy::RuleAction::Deny,
                    _ => {
                        error = Some(format!("未知规则动作：{action}"));
                        break;
                    }
                };
                let prefix = prefix.trim();
                if prefix.is_empty() {
                    error = Some("规则前缀不能为空".into());
                    break;
                }
                parsed.push(crate::capabilities::policy::ExecRule {
                    prefix: prefix.into(),
                    action,
                });
            }
            if let Some(error) = error {
                self.status = error.into();
            } else {
                self.book.sessions[selected].config.exec_rules = parsed;
                self.persist_sessions();
                self.status = "命令规则已保存".into();
            }
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak("浏览器目标不会注册 shell 工具；沙箱与命令审批仅在桌面版执行。");
        }
    }

    /// Prompt tabs commit through the same TOML decoder/validator. Merge into
    /// the applied document rather than regenerating unrelated settings. A
    /// full-editor draft or a disk change always wins over this scoped save.
    pub(crate) fn save_prompt(
        &mut self,
        prompt: Prompt,
        original: &str,
        text: &str,
    ) -> Result<(), String> {
        let state = &mut self.controls.config;
        if self.book.prompts.get(prompt) != original
            || state.dirty()
            || state.pending_external.is_some()
            || state
                .io
                .read()?
                .as_deref()
                .is_some_and(|disk| disk != state.applied)
        {
            return Err(i18n::t(self.book.language, Key::ConfigConflict).into());
        }
        let mut document = Document::parse(&state.applied)?;
        document.prompts.set(prompt, text);
        document.prompts = document.prompts.complete();
        document.validate(&self.book)?;
        let serialized = document.to_toml()?;
        state.io.write(&serialized)?;
        self.book.prompts = document.prompts.into_overrides();
        state.mark_applied(serialized);
        Ok(())
    }

    pub(crate) fn start_config_ai(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        if self.controls.config.pending_external.is_some() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigConflict).into());
            return;
        }
        let request = self.controls.config.ai_request.trim().to_owned();
        if request.is_empty() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNeedRequest).into());
            return;
        }
        let editor = self.controls.config.editor.clone();
        if editor.len() > 128 * 1024 {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiTooLarge).into());
            return;
        }
        let session = &self.book.sessions[self.selected];
        let Some(model) = session
            .config
            .selected_model(&self.controls.catalog)
            .cloned()
        else {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        };
        if session.config.is_local_demo() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        }
        let Some(provider) = self.book.model_provider(&model.key.provider).cloned() else {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        };
        let model_keys = self
            .controls
            .catalog
            .iter()
            .map(|model| &model.key)
            .filter(|key| self.book.model_provider(&key.provider).is_some())
            .collect::<Vec<_>>();
        let models = match serde_json::to_string(&model_keys) {
            Ok(models) => models,
            Err(error) => {
                self.controls.config.error = Some(error.to_string());
                return;
            }
        };
        let book_baseline = match Document::from_book(&self.book).to_toml() {
            Ok(text) => text,
            Err(error) => {
                self.controls.config.error = Some(error);
                return;
            }
        };
        let input = config_ui::ProposalInput {
            editor: &editor,
            book_baseline,
            request: &request,
            guidance: self.book.prompts.get(Prompt::ConfigAssistant),
            active_root: session.threads[0].id,
            models: &models,
        };
        match config_ui::start(&provider, &model, input) {
            Ok(assistant) => {
                self.controls.config.ai = Some(assistant);
                self.controls.config.error = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigAiRunning).into());
                ctx.request_repaint();
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn poll_config_ai(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let Some(ai) = self.controls.config.ai.as_mut() else {
            return;
        };
        ai.poll();
        let done = ai.done;
        let handled = ai.handled;
        if !done || handled {
            if !done {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        ai.handled = true;
        if ai.error.is_none()
            && (!Document::from_book(&self.book)
                .to_toml()
                .is_ok_and(|book| ai.is_for(&self.controls.config.editor, &book))
                || self.controls.config.pending_external.is_some()
                || !self.controls.config.io.read().is_ok_and(|disk| {
                    disk.as_deref() == Some(self.controls.config.applied.as_str())
                }))
        {
            let error = i18n::t(lang, Key::ConfigProposalStale);
            ai.error = Some(error.into());
            self.controls.config.error = Some(error.into());
            ctx.request_repaint();
            return;
        }
        let output = ai.output.clone();
        let error = ai.error.clone();
        if let Some(error) = error {
            self.controls.config.error =
                Some(format!("{}: {error}", i18n::t(lang, Key::ConfigAiFailed)));
            return;
        }
        let text = config_ui::strip_fences(&output);
        match Document::parse(&text).and_then(|document| document.validate(&self.book)) {
            Ok(()) => {
                self.controls.config.editor = text;
                self.controls.config.error = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigAiLoaded).into());
            }
            Err(error) => {
                // Keep the invalid proposal in its preview only. Do not offer
                // Apply or replace the user's in-progress configuration.
                ai.error = Some(error.clone());
                self.controls.config.error = Some(error);
            }
        }
        ctx.request_repaint();
    }

    /// Validates, optionally writes, then applies a TOML document. The write
    /// happens before the in-memory apply so a failed write cannot leave the UI
    /// showing settings that were never persisted.
    pub(crate) fn install_config(
        &mut self,
        text: &str,
        write: bool,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let document = Document::parse(text)?;
        document.validate(&self.book)?;
        document.apply(&mut self.book)?;
        // A user may paste a plaintext key into the editor. Apply it to the
        // live book, then persist only a keyring/memory reference.
        let serialized = if crate::secrets::contains_inline_secret(text) {
            Document::from_book(&self.book).to_toml()?
        } else {
            text.to_owned()
        };
        if write {
            self.controls.config.io.write(&serialized)?;
        }
        self.persist_state_only();
        self.after_config_change(ctx);
        Ok(())
    }

    pub(crate) fn after_config_change(&mut self, ctx: &egui::Context) {
        // The TOML is the source of truth for UI size/theme too, so applying it
        // must update egui's global styles and palette, not just the Book.
        crate::theme::apply_ui_font_size(ctx, self.book.font_size);
        if self.book.theme != self.theme_kind {
            self.apply_theme_kind(ctx, self.book.theme, crate::layout_scale(ctx));
        }
        // Formula textures are sized from the font scale; re-warm the visible
        // session after any config apply instead of keeping old-size rasters.
        self.warmed_thread = None;
        self.keymap = crate::keymap::Keymap::from_records(&self.book.keybindings);
        let providers = self
            .book
            .model_providers
            .iter()
            .filter_map(|provider| provider.endpoint_id())
            .collect::<HashSet<_>>();
        self.controls
            .catalog
            .retain(|model| providers.contains(&model.key.provider));
        self.controls.workspace_context.clear();
        self.controls.file_trees.clear();
        self.controls.file_tree_states.clear();
        ctx.request_repaint();
    }

    fn normalized_config_text(&self, text: &str) -> String {
        if crate::secrets::contains_inline_secret(text) {
            Document::from_book(&self.book)
                .to_toml()
                .unwrap_or_else(|_| text.to_owned())
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn save_config_from_editor(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let text = self.controls.config.editor.clone();
        match self.install_config(&text, true, ctx) {
            Ok(()) => {
                let applied = self.normalized_config_text(&text);
                self.controls.config.editor = applied.clone();
                self.controls.config.mark_applied(applied);
                self.controls.config.ai = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigSaved).into());
                self.status = Notice::Text(i18n::t(lang, Key::ConfigSaved).into());
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn reload_config_from_store(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        match self.controls.config.io.read() {
            Ok(Some(text)) => {
                if text == self.controls.config.applied {
                    self.controls.config.notice = Some(i18n::t(lang, Key::ConfigReloaded).into());
                    return;
                }
                self.controls.config.observed = text.clone();
                match self.install_config(&text, false, ctx) {
                    Ok(()) => {
                        self.controls.config.mark_applied(text);
                        self.controls.config.notice =
                            Some(i18n::t(lang, Key::ConfigReloaded).into());
                        self.status = Notice::Text(i18n::t(lang, Key::ConfigReloaded).into());
                    }
                    Err(error) => {
                        self.controls.config.editor = text;
                        self.controls.config.error = Some(error.clone());
                        self.status = Notice::Error(error.into());
                    }
                }
            }
            Ok(None) => {
                self.controls.config.error = Some(i18n::t(lang, Key::ConfigMissing).into());
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn apply_external_config(&mut self, text: String, ctx: &egui::Context) {
        let lang = self.book.language;
        match self.install_config(&text, false, ctx) {
            Ok(()) => {
                let applied = self.normalized_config_text(&text);
                if applied != text
                    && let Err(error) = self.controls.config.io.write(&applied)
                {
                    self.controls.config.error = Some(error);
                    return;
                }
                self.controls.config.editor = applied.clone();
                self.controls.config.mark_applied(applied);
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigReloaded).into());
                self.status = Notice::Text(i18n::t(lang, Key::ConfigReloaded).into());
            }
            Err(error) => {
                self.controls.config.editor = text.clone();
                self.controls.config.observed = text;
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    /// Polls the file/sessionStorage mirror. External changes apply only to a
    /// clean editor; otherwise the conflict is surfaced and the user chooses.
    pub(crate) fn poll_config(&mut self, ctx: &egui::Context) {
        self.poll_config_ai(ctx);
        if !self.controls.config.io.watches() {
            return;
        }
        let now = ctx.input(|input| input.time);
        if now < self.controls.config.last_poll + config_ui::POLL_INTERVAL {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            return;
        }
        self.controls.config.last_poll = now;
        let read = self.controls.config.io.read();
        match read {
            Ok(Some(text)) if text != self.controls.config.observed => {
                self.controls.config.observed = text.clone();
                if self.controls.config.dirty() {
                    self.controls.config.pending_external = Some(text);
                    self.controls.config.notice =
                        Some(i18n::t(self.book.language, Key::ConfigConflict).into());
                } else {
                    self.apply_external_config(text, ctx);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => {
                if !self.controls.config.observed.is_empty() {
                    self.controls.config.observed.clear();
                    self.controls.config.error =
                        Some(i18n::t(self.book.language, Key::ConfigMissing).into());
                }
            }
            Err(error) => {
                let error = error.to_string();
                if self.controls.config.error.as_deref() != Some(error.as_str()) {
                    self.controls.config.error = Some(error);
                }
            }
        }
    }
}
