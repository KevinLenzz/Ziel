use super::*;

impl Harness {
    /// Session-scoped operations (branch / fork / delegate / peer). Lives in a per-session
    /// dialog, not in the global 「更多」 view, so more-view settings stay focus-independent.
    pub(crate) fn session_manage(&mut self, ui: &mut egui::Ui, scale: f32) -> bool {
        ui.horizontal_wrapped(|ui| {
            if ui.button("创建会话").clicked() {
                let session = &self.book.sessions[self.selected];
                let (workspace, node) = (session.workspace, session.node);
                match node {
                    Some(node) => self.open_new_session_in_node(workspace, node),
                    None => self.open_new_session(workspace),
                }
            }
            if ui.button("创建工作区").clicked() {
                self.open_new_workspace();
            }
            if ui.button("恢复已归档对话").clicked() {
                for session in &mut self.book.sessions {
                    session.archived = false;
                }
                self.persist_sessions();
            }
        });
        let mut next = self.selected;
        egui::ComboBox::from_id_salt("more-session")
            .selected_text(&self.book.sessions[next].title)
            .show_ui(ui, |ui| {
                for (index, s) in self
                    .book
                    .sessions
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| self.book.is_visible(*index))
                {
                    let text = if s.parent.is_some() {
                        format!("子代理 · {}", s.title)
                    } else {
                        s.title.clone()
                    };
                    ui.selectable_value(&mut next, index, text);
                }
            });
        if next != self.selected {
            self.choose_chat(next, false);
        }
        let old = self.active_thread();
        if self.book.is_repo_session(self.selected) {
            let s = &mut self.book.sessions[self.selected];
            egui::ComboBox::from_id_salt("branch")
                .selected_text(&s.thread().name)
                .show_ui(ui, |ui| {
                    for (index, thread) in s.threads.iter().enumerate() {
                        ui.selectable_value(&mut s.active, index, &thread.name);
                    }
                });
            if self.active_thread() != old {
                if !self.draft.is_empty() {
                    self.controls.drafts.insert(old, mem::take(&mut self.draft));
                }
                self.switch_view(old);
                self.persist_sessions();
            }
            labeled_row(ui, button_row_height(ui), |ui| {
                let branch = ui.add(
                    egui::TextEdit::singleline(&mut self.controls.branch_name)
                        .desired_width(160.)
                        .hint_text("新分支名称"),
                );
                let branch = branch.accessible_name("新分支名称");
                clipboard::edit_menu(&branch, scale);
                if ui.button("从当前历史分叉").clicked() {
                    let old = self.active_thread();
                    let name = self.controls.branch_name.trim();
                    let name = if name.is_empty() {
                        format!("分支 {}", self.book.sessions[self.selected].threads.len())
                    } else {
                        name.into()
                    };
                    self.park_draft();
                    match self.book.fork(self.selected, name, &mut *self.store) {
                        Ok(()) => {
                            self.switch_view(old);
                            self.controls.branch_name.clear();
                            self.persist_sessions();
                        }
                        Err(error) => {
                            self.restore_draft();
                            self.status = error.into();
                        }
                    }
                }
            });
            ui.separator();
        }
        ui.collapsing("委派与会话消息", |ui| self.delegation_ui(ui, scale));
        ui.collapsing("会话目标与计划", |ui| self.goal_ui(ui, scale));
        ui.collapsing("后台任务", |ui| self.background_ui(ui));
        let lang = self.book.language;
        if ui
            .button(i18n::t(lang, Key::ExportJsonl))
            .on_hover_text("导出当前分支的已保存问答为每行一个 JSON 对象；不执行新请求。")
            .clicked()
        {
            let thread = self.book.sessions[self.selected].thread().id;
            match crate::session_export::jsonl(&mut *self.store, thread) {
                Ok(text) if text.is_empty() => {
                    self.status = i18n::t(lang, Key::ExportJsonlEmpty).into();
                }
                Ok(text) => {
                    ui.ctx().copy_text(text);
                    self.status = i18n::t(lang, Key::ExportJsonlDone).into();
                }
                Err(error) => {
                    self.status =
                        format!("{}: {error}", i18n::t(lang, Key::ExportJsonlFailed)).into();
                }
            }
        }

        if self.book.sessions[self.selected].is_workspace_session() {
            ui.separator();
            ui.collapsing("当前工作区规则与索引", |ui| {
                self.workspace_details(ui)
            });
        }
        ui.collapsing("当前会话状态预览（本地演示）", |ui| {
            let conversation = &mut self.conversations[self.selected];
            session_status::demo_menu(
                ui,
                &mut conversation.task_status,
                &mut conversation.llm_connection,
            );
        });
        ui.button(i18n::t(self.book.language, Key::Close)).clicked()
    }

    pub(crate) fn delegation_ui(&mut self, ui: &mut egui::Ui, scale: f32) {
        ui.label("子代理从单独上下文开始，仅回传摘录。这里不会自动执行模型建议的工具。");
        let delegation = ui.add(
            egui::TextEdit::multiline(&mut self.controls.delegation)
                .desired_rows(2)
                .hint_text("子代理任务"),
        );
        let delegation = delegation.accessible_name("子代理任务");
        clipboard::edit_menu(&delegation, scale);
        if ui.button("委派给仅聊天子代理").clicked() && !self.controls.delegation.trim().is_empty()
        {
            let prompt = self.controls.delegation.trim().to_owned();
            let jobs = &self.controls.jobs;
            let title = format!("子代理：{}", memory_title(&prompt));
            match self.book.delegate(
                self.selected,
                title,
                Permission::ChatOnly,
                |id| jobs.is_active(id),
                &mut *self.store,
            ) {
                Ok(index) => {
                    self.conversations.push(Conversation::default());
                    self.persist_sessions();
                    let thread = self.book.sessions[index].thread().id;
                    match self.submit((index, thread), &prompt, &mut Vec::new(), None, ui.ctx()) {
                        Ok(()) => self.controls.delegation.clear(),
                        Err(error) => self.status = error.into(),
                    }
                }
                Err(error) => self.status = error.into(),
            }
        }
        let ws = self.book.sessions[self.selected].workspace;
        let eligible = |index: usize| {
            index != self.selected
                && self
                    .book
                    .sessions
                    .get(index)
                    .is_some_and(|s| s.workspace == ws && !s.archived)
        };
        if self.controls.peer.is_some_and(|index| !eligible(index)) {
            self.controls.peer = None;
        }
        egui::ComboBox::from_id_salt("peer-target")
            .selected_text(
                self.controls
                    .peer
                    .map_or("选择同工作区会话", |i| &self.book.sessions[i].title),
            )
            .show_ui(ui, |ui| {
                for (index, session) in self
                    .book
                    .sessions
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| eligible(*i))
                {
                    ui.selectable_value(&mut self.controls.peer, Some(index), &session.title);
                }
            });
        let peer = ui.add(
            egui::TextEdit::singleline(&mut self.controls.peer_message).hint_text("发给同伴的消息"),
        );
        let peer = peer.accessible_name("发给同伴的消息");
        clipboard::edit_menu(&peer, scale);
        if ui.button("发送会话消息").clicked()
            && let Some(target) = self.controls.peer
        {
            match self
                .book
                .send_peer(self.selected, target, &self.controls.peer_message)
            {
                Ok(()) => {
                    self.controls.peer_message.clear();
                    self.status = "已投递到目标分支的消息箱".into();
                    self.persist_sessions();
                }
                Err(error) => self.status = error.into(),
            }
        }
        for (from, summary, text) in self.book.sessions[self.selected].thread().messages().rev() {
            ui.label(format!(
                "{} · #{from}：{text}",
                if summary {
                    "子代理摘录"
                } else {
                    "同伴消息"
                }
            ));
        }
    }

    /// Goal and plan controls. Both are per-session state: the goal is injected
    /// into future context, while plan mode narrows the send snapshot to
    /// read-only tools. Neither changes the persisted permission tier.
    pub(crate) fn goal_ui(&mut self, ui: &mut egui::Ui, scale: f32) {
        let selected = self.selected;
        if self.controls.goal_session != Some(selected) {
            self.controls.goal_session = Some(selected);
            self.controls.goal_draft = self.book.sessions[selected]
                .goal
                .as_ref()
                .map(|goal| goal.objective.clone())
                .unwrap_or_default();
        }
        let goal = self.book.sessions[selected].goal.clone();
        match &goal {
            Some(goal) if goal.paused => {
                ui.colored_label(ui.visuals().warn_fg_color, "目标已暂停，不会注入新请求。");
            }
            Some(goal) => {
                ui.weak(format!("当前目标：{}", goal.objective));
            }
            None => {
                ui.weak("尚未设置目标。目标会跨轮次保留，但暂停后不再发送给模型。");
            }
        }
        let field = ui.add(
            egui::TextEdit::multiline(&mut self.controls.goal_draft)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("例如：完成迁移并保持全部测试通过"),
        );
        let field = field.accessible_name("会话目标");
        clipboard::edit_menu(&field, scale);
        ui.horizontal_wrapped(|ui| {
            if ui.button("保存目标").clicked() {
                let objective = self.controls.goal_draft.trim().to_owned();
                if objective.is_empty() {
                    self.book.sessions[selected].goal = None;
                } else if objective.chars().count() > 4000 {
                    self.status = "目标不能超过 4000 个字符".into();
                    return;
                } else {
                    self.book.sessions[selected].goal = Some(crate::sessions::Goal {
                        objective,
                        paused: false,
                    });
                }
                self.persist_sessions();
            }
            if goal.is_some()
                && ui
                    .button(if goal.as_ref().is_some_and(|g| g.paused) {
                        "恢复目标"
                    } else {
                        "暂停目标"
                    })
                    .clicked()
            {
                if let Some(goal) = &mut self.book.sessions[selected].goal {
                    goal.paused = !goal.paused;
                }
                self.persist_sessions();
            }
            if goal.is_some() && ui.button("清除目标").clicked() {
                self.book.sessions[selected].goal = None;
                self.controls.goal_draft.clear();
                self.persist_sessions();
            }
        });
        ui.separator();
        let mut plan_mode = self.book.sessions[selected].config.plan_mode;
        if ui
            .checkbox(&mut plan_mode, "计划模式（只读，先提出计划）")
            .on_hover_text(
                "开启后本轮只提供只读文件工具，不会写入文件或运行 shell；关闭后恢复原权限。",
            )
            .changed()
        {
            self.book.sessions[selected].config.plan_mode = plan_mode;
            self.persist_sessions();
        }
        if plan_mode {
            ui.weak("计划模式会临时把本会话的工具权限限制为只读。");
        }
    }

    /// Native background jobs survive the tool call that started them. The
    /// browser list is always empty and says so instead of pretending a child
    /// process exists.
    pub(crate) fn background_ui(&mut self, ui: &mut egui::Ui) {
        if cfg!(target_arch = "wasm32") {
            ui.weak("浏览器没有本机进程；后台任务仅在桌面版可用。");
            return;
        }
        let Some(root) = self.workspace_root(self.selected) else {
            ui.weak("当前会话没有工作区根目录，后台任务不可用。");
            return;
        };
        let jobs = self.background.list_for(&root);
        if jobs.is_empty() {
            ui.weak("没有后台任务。模型可用 background_shell 启动长命令。");
            return;
        }
        for job in jobs {
            ui.push_id(("background-job", job.id), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let state = if job.running {
                        "运行中".to_owned()
                    } else {
                        format!("已结束（{:?}）", job.exit_code)
                    };
                    ui.label(format!("#{} {} · {}", job.id, job.command, state));
                    if job.running && ui.button("停止").clicked() {
                        match self.background.stop_for(job.id, &root) {
                            Ok(()) => self.status = format!("已停止后台任务 #{}", job.id).into(),
                            Err(error) => self.status = error.into(),
                        }
                    }
                });
                if let Ok(output) = self.background.output_for(job.id, 0, &root)
                    && !output.is_empty()
                {
                    egui::CollapsingHeader::new("最近输出")
                        .id_salt(("background-output", job.id))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.monospace(
                                output
                                    .chars()
                                    .rev()
                                    .take(4000)
                                    .collect::<String>()
                                    .chars()
                                    .rev()
                                    .collect::<String>(),
                            );
                        });
                }
            });
        }
    }

    pub(crate) fn add_workspace(&mut self, title: &str, path: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("请输入工作区名称".into());
        }
        let mut root = None;
        let path = path.trim();
        if session_worktree::available() && !path.is_empty() {
            let candidate = PathBuf::from(path);
            if !candidate.is_absolute() || !candidate.is_dir() {
                return Err("请输入存在的本机绝对目录".into());
            }
            root = Some(candidate);
        }
        self.book.workspaces.push(Workspace {
            title: title.into(),
            root,
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        if let Err(error) = self.book.save(&mut *self.store) {
            self.book.workspaces.pop();
            return Err(format!("工作区未保存：{error}"));
        }
        self.workspace_open = true;
        self.status = format!("已创建工作区「{title}」").into();
        Ok(())
    }

    pub(crate) fn workspace_root(&self, index: usize) -> Option<PathBuf> {
        let session = &self.book.sessions[index];
        if !session.is_workspace_session() {
            return None;
        }
        // A worktree is a full checkout; the node folder still scopes the
        // session inside that checkout. Without a worktree the same folder is
        // resolved under the workspace root.
        let base = session
            .worktree
            .as_ref()
            .map(|tree| tree.path.clone())
            .or_else(|| self.book.workspaces[session.workspace].root.clone())?;
        let Some(node) = self.book.session_node(index) else {
            return Some(base);
        };
        let folder = node.folder.trim();
        if folder.is_empty() || folder == "." {
            Some(base)
        } else {
            Some(base.join(folder))
        }
    }

    pub(crate) fn refresh_workspace(&mut self, root: &std::path::Path) -> Result<(), String> {
        let snapshot = workspace_context::scan(root)?;
        self.controls
            .workspace_context
            .insert(root.to_owned(), snapshot);
        Ok(())
    }

    /// Scans the full Files tree once per root. The result (including a scan
    /// error) is cached so the pane does not touch the disk every frame.
    pub(crate) fn ensure_file_tree(&mut self, root: &std::path::Path) {
        if self.controls.file_trees.contains_key(root) {
            return;
        }
        let tree = crate::file_tree::scan(root);
        self.controls.file_trees.insert(root.to_owned(), tree);
    }

    pub(crate) fn workspace_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        let workspace = self.book.sessions[self.selected].workspace;
        ui.label(&self.book.workspaces[workspace].title);
        if let Some(node) = self.book.session_node(self.selected) {
            ui.label(format!(
                "{}：{} · {}",
                i18n::t(lang, Key::NodeLabel),
                node.title,
                node.folder
            ));
            if node.repo {
                ui.weak(i18n::t(lang, Key::NodeRepoTools));
            }
        }
        let current = self.book.workspaces[workspace]
            .default_config
            .as_ref()
            .map_or("继承全局默认模型", |config| {
                config.model.model.as_str()
            });
        ui.label(format!("新会话模型：{current}"));
        if ui.button("用当前会话模型作为此工作区默认").clicked() {
            let mut config = AiConfig::default();
            if let Some(model) = self.book.sessions[self.selected]
                .config
                .selected_model(&self.controls.catalog)
            {
                config.select_model(model);
                self.book.workspaces[workspace].default_config = Some(config);
                self.persist_sessions();
            } else {
                self.status = "当前模型不可用".into();
            }
        }
        if self.book.workspaces[workspace].default_config.is_some()
            && ui.button("恢复继承全局默认模型").clicked()
        {
            self.book.workspaces[workspace].default_config = None;
            self.persist_sessions();
        }
        let Some(root) = self.workspace_root(self.selected) else {
            ui.weak("没有配置本机目录；浏览器不会访问本机文件。");
            return;
        };
        ui.label(root.display().to_string());
        if ui.button("读取或刷新规则与文件索引").clicked()
            && let Err(error) = self.refresh_workspace(&root)
        {
            self.status = error.into();
        }
        if let Some(snapshot) = self.controls.workspace_context.get(&root) {
            ui.collapsing("AGENTS.md 摘录", |ui| {
                ui.label(if snapshot.rules.is_empty() {
                    "未发现规则"
                } else {
                    &snapshot.rules
                });
            });
            ui.collapsing(
                format!("文件索引（{} 条）", snapshot.paths.len()),
                |ui| {
                    for path in &snapshot.paths {
                        ui.label(path);
                    }
                },
            );
        }
    }

    pub(crate) fn models_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DefaultModel));
        let before: AiConfig = self.book.default_config.clone();
        let current = if before.is_local_demo() {
            i18n::t(lang, Key::LocalDemoNoModel)
        } else {
            before
                .selected_model(&self.controls.catalog)
                .map_or(before.model.model.as_str(), |model| &model.label)
        };
        ui.menu_button(current, |ui| {
            ai_config::model_submenu(
                ui,
                &mut self.book.default_config,
                &self.controls.catalog,
                lang,
            )
        });
        if self.book.default_config != before {
            self.persist_sessions();
        }
        ui.separator();
        ui.heading(i18n::t(lang, Key::Providers));
        ui.label(i18n::t(lang, Key::ProvidersHelp));
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmCors));
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
        } else {
            ui.weak(i18n::t(lang, Key::NativeSettingsStorage));
        }
        let mut changed = false;
        let mut endpoints_changed = false;
        let mut connect = None;
        let mut remove = None;
        for (index, provider) in self.book.model_providers.iter_mut().enumerate() {
            ui.push_id(("provider-row", index), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    ui.strong(format!("{} {}", i18n::t(lang, Key::Provider), index + 1));
                    let previous_id = provider.endpoint_id();
                    let previous_base = provider.base.clone();
                    let base_changed =
                        labeled_input(ui, i18n::t(lang, Key::ModelBaseUrl), |ui, label_id| {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut provider.base).desired_width(360.),
                            );
                            let response = response.labelled_by(label_id);
                            clipboard::edit_menu(&response, scale);
                            response.changed()
                        });
                    let current_id = if base_changed {
                        provider.endpoint_id()
                    } else {
                        previous_id.clone()
                    };
                    if previous_id != current_id {
                        endpoints_changed = true;
                        if let Some(id) = previous_id {
                            // Retyping a destination must not silently transfer its credentials.
                            crate::secrets::forget(
                                "model",
                                &crate::secrets::stable_id(&previous_base),
                                &previous_base,
                            );
                            provider.api_key.clear();
                            self.controls.discoveries.remove(&id);
                        }
                    }
                    changed |= base_changed;
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let response = ui.add_enabled(
                                current_id.is_some(),
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(360.),
                            );
                            let response = response.labelled_by(label_id);
                            clipboard::edit_menu(&response, scale);
                            if response.changed()
                                && let Some(id) = &current_id
                            {
                                self.controls.discoveries.remove(id);
                            }
                            response.changed()
                        });
                    crate::widgets::labeled_actions(ui, |ui| {
                        if ui.button(i18n::t(lang, Key::ConnectOrUpdate)).clicked() {
                            connect = Some(index);
                        }
                        if ui.button(i18n::t(lang, Key::Remove)).clicked() {
                            remove = Some(index);
                        }
                    });
                });
            });
        }
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            self.book
                .model_providers
                .push(ModelProviderSettings::default());
            changed = true;
        }
        if let Some(index) = remove {
            let removed = self.book.model_providers.remove(index);
            crate::secrets::forget(
                "model",
                &crate::secrets::stable_id(&removed.base),
                &removed.base,
            );
            if let Some(id) = removed.endpoint_id() {
                self.controls.discoveries.remove(&id);
                if !self
                    .book
                    .model_providers
                    .iter()
                    .any(|row| row.endpoint_id().as_deref() == Some(id.as_str()))
                {
                    self.book.cache_models(&id, &[]);
                }
            }
            changed = true;
            endpoints_changed = true;
        }
        if endpoints_changed {
            self.controls.catalog = self.book.configured_models();
            self.controls
                .discoveries
                .retain(|id, _| self.book.model_provider(id).is_some());
        }
        if changed {
            self.persist_sessions();
        }
        if let Some(index) = connect {
            self.connect_provider(index, ui.ctx());
        }
        ui.weak(i18n::t(lang, Key::ModelsFooter));
    }

    /// Global archive management. Workspaces and sessions are listed
    /// separately because archiving a workspace hides the whole container
    /// without changing its sessions' own archive flags.
    pub(crate) fn archive_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::ArchiveTitle));
        ui.label(i18n::t(lang, Key::ArchiveHint));
        ui.add_space(8.);

        let workspaces: Vec<usize> = (CHAT_CONTAINER + 1..self.book.workspaces.len())
            .filter(|&workspace| self.book.workspaces[workspace].archived)
            .collect();
        let nodes: Vec<(usize, u64)> = self
            .book
            .workspaces
            .iter()
            .enumerate()
            .flat_map(|(workspace, entry)| entry.nodes.iter().map(move |node| (workspace, node.id)))
            .filter(|(_, node)| self.book.archived_nodes.contains(node))
            .collect();
        let sessions: Vec<usize> = self
            .book
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| session.archived)
            .map(|(index, _)| index)
            .collect();
        if workspaces.is_empty() && nodes.is_empty() && sessions.is_empty() {
            ui.weak(i18n::t(lang, Key::ArchiveEmpty));
            return;
        }

        let mut restore_workspace = None;
        let mut restore_node = None;
        let mut restore_session = None;
        let mut restore_all = false;
        let mut delete = None;
        if !workspaces.is_empty() {
            ui.heading(i18n::t(lang, Key::ArchiveWorkspaces));
            let column = crate::widgets::widest_label(
                ui,
                workspaces
                    .iter()
                    .map(|&workspace| self.book.workspaces[workspace].title.as_str()),
            ) + ui.spacing().item_spacing.x;
            for &workspace in &workspaces {
                let count = self.book.deletion_plan_workspace(workspace).len();
                crate::widgets::labeled_row_with_column(
                    ui,
                    &self.book.workspaces[workspace].title,
                    column,
                    |ui, _| {
                        ui.weak(i18n::archive_session_count(lang, count));
                        if ui.button(i18n::t(lang, Key::ArchiveRestore)).clicked() {
                            restore_workspace = Some(workspace);
                        }
                        if delete_button(ui, lang) {
                            delete = Some(ArchiveDeleteTarget::Workspace(workspace));
                        }
                    },
                );
            }
            ui.add_space(8.);
        }
        if !nodes.is_empty() {
            ui.heading(i18n::t(lang, Key::ArchiveNodes));
            let rows: Vec<(usize, u64, String, Vec<String>)> = nodes
                .iter()
                .filter_map(|&(workspace, node)| {
                    let entry = self.book.node(workspace, Some(node))?;
                    let mut chips = vec![self.book.workspaces[workspace].title.clone()];
                    if self.book.workspaces[workspace].archived {
                        chips.push(i18n::t(lang, Key::ArchiveWorkspaceArchived).to_owned());
                    }
                    chips.push(i18n::archive_session_count(
                        lang,
                        self.book.deletion_plan_node(workspace, node).len(),
                    ));
                    Some((workspace, node, entry.title.clone(), chips))
                })
                .collect();
            let column = crate::widgets::widest_label(ui, rows.iter().map(|row| row.2.as_str()))
                + ui.spacing().item_spacing.x;
            let chips = crate::widgets::widest_chip_row(
                ui,
                &rows.iter().map(|row| row.3.clone()).collect::<Vec<_>>(),
            ) + ui.spacing().item_spacing.x;
            for (workspace, node, title, meta) in rows {
                crate::widgets::labeled_row_with_column(ui, title, column, |ui, _| {
                    crate::widgets::fixed_slot(ui, chips, |ui| {
                        for chip in &meta {
                            ui.weak(chip);
                        }
                    });
                    if ui.button(i18n::t(lang, Key::ArchiveRestore)).clicked() {
                        restore_node = Some(node);
                    }
                    if delete_button(ui, lang) {
                        delete = Some(ArchiveDeleteTarget::Node { workspace, node });
                    }
                });
            }
            ui.add_space(8.);
        }
        if !sessions.is_empty() {
            ui.heading(i18n::t(lang, Key::ArchiveSessions));
            let rows: Vec<(usize, String, Vec<String>)> = sessions
                .iter()
                .map(|&session| {
                    let entry = &self.book.sessions[session];
                    let workspace = &self.book.workspaces[entry.workspace];
                    let mut chips = vec![workspace.title.clone()];
                    if workspace.archived {
                        chips.push(i18n::t(lang, Key::ArchiveWorkspaceArchived).to_owned());
                    }
                    (session, entry.title.clone(), chips)
                })
                .collect();
            let column = crate::widgets::widest_label(ui, rows.iter().map(|row| row.1.as_str()))
                + ui.spacing().item_spacing.x;
            let chips = crate::widgets::widest_chip_row(
                ui,
                &rows.iter().map(|row| row.2.clone()).collect::<Vec<_>>(),
            ) + ui.spacing().item_spacing.x;
            for (session, title, meta) in rows {
                crate::widgets::labeled_row_with_column(ui, title, column, |ui, _| {
                    crate::widgets::fixed_slot(ui, chips, |ui| {
                        for chip in &meta {
                            ui.weak(chip);
                        }
                    });
                    if ui.button(i18n::t(lang, Key::ArchiveRestore)).clicked() {
                        restore_session = Some(session);
                    }
                    if delete_button(ui, lang) {
                        delete = Some(ArchiveDeleteTarget::Session(session));
                    }
                });
            }
        }
        ui.add_space(8.);
        if ui.button(i18n::t(lang, Key::ArchiveRestoreAll)).clicked() {
            restore_all = true;
        }

        if let Some(workspace) = restore_workspace {
            self.book.workspaces[workspace].archived = false;
        }
        if let Some(node) = restore_node {
            self.book.restore_node(node);
        }
        if let Some(session) = restore_session {
            self.book.sessions[session].archived = false;
        }
        if restore_all {
            for workspace in &mut self.book.workspaces {
                workspace.archived = false;
            }
            for session in &mut self.book.sessions {
                session.archived = false;
            }
            self.book.archived_nodes.clear();
        }
        if restore_workspace.is_some()
            || restore_node.is_some()
            || restore_session.is_some()
            || restore_all
        {
            self.persist_sessions();
            ui.ctx().request_repaint();
        }
        if let Some(target) = delete {
            self.controls.dialog = Some(Dialog::DeleteArchived { target });
            ui.ctx().request_repaint();
        }
    }

    /// Confirmation body for 「永远删除」. Read-only: the book and transcripts
    /// change only after the red confirm button returns `Confirm`.
    pub(crate) fn delete_archived_dialog(
        &self,
        ui: &mut egui::Ui,
        target: ArchiveDeleteTarget,
        lang: Lang,
    ) -> Option<DialogAction> {
        let (prompt, worktree) = match target {
            ArchiveDeleteTarget::Workspace(index) => {
                let Some(workspace) = self.book.workspaces.get(index) else {
                    ui.weak(i18n::t(lang, Key::ArchiveEmpty));
                    return None;
                };
                let plan = self.book.deletion_plan_workspace(index);
                let worktree = plan
                    .iter()
                    .any(|&session| self.book.sessions[session].worktree.is_some());
                (
                    i18n::delete_workspace_prompt(lang, &workspace.title, plan.len()),
                    worktree,
                )
            }
            ArchiveDeleteTarget::Session(index) => {
                let Some(session) = self.book.sessions.get(index) else {
                    ui.weak(i18n::t(lang, Key::ArchiveEmpty));
                    return None;
                };
                let plan = self.book.deletion_plan_session(index);
                let worktree = plan
                    .iter()
                    .any(|&session| self.book.sessions[session].worktree.is_some());
                (
                    i18n::delete_session_prompt(
                        lang,
                        &session.title,
                        session.threads.len(),
                        plan.len(),
                    ),
                    worktree,
                )
            }
            ArchiveDeleteTarget::Node { workspace, node } => {
                let Some(entry) = self.book.node(workspace, Some(node)) else {
                    ui.weak(i18n::t(lang, Key::ArchiveEmpty));
                    return None;
                };
                let plan = self.book.deletion_plan_node(workspace, node);
                let worktree = plan
                    .iter()
                    .any(|&session| self.book.sessions[session].worktree.is_some());
                (
                    i18n::delete_node_prompt(lang, &entry.title, plan.len()),
                    worktree,
                )
            }
        };
        ui.label(prompt);
        ui.colored_label(
            ui.visuals().error_fg_color,
            i18n::t(lang, Key::ArchiveDeleteWarning),
        );
        if worktree {
            ui.weak(i18n::t(lang, Key::ArchiveDeleteWorktreeNote));
        }
        ui.add(egui::Button::new(
            egui::RichText::new(i18n::t(lang, Key::ArchiveDeleteConfirm))
                .color(ui.visuals().error_fg_color),
        ))
        .clicked()
        .then_some(DialogAction::Confirm)
    }

    /// Permanently deletes the confirmed archive target. Transcript files are
    /// removed through the store first; the book then drops the sessions so a
    /// failed file removal cannot leave a visible half-deleted conversation.
    pub(crate) fn delete_archived(&mut self, target: ArchiveDeleteTarget) {
        let lang = self.book.language;
        let old_active = self.active_thread();
        let old_root = match target {
            ArchiveDeleteTarget::Workspace(index) => self
                .book
                .workspaces
                .get(index)
                .and_then(|workspace| workspace.root.clone()),
            ArchiveDeleteTarget::Node { .. } | ArchiveDeleteTarget::Session(_) => None,
        };
        let title = match target {
            ArchiveDeleteTarget::Workspace(index) => self
                .book
                .workspaces
                .get(index)
                .map(|workspace| workspace.title.clone()),
            ArchiveDeleteTarget::Node { workspace, node } => self
                .book
                .node(workspace, Some(node))
                .map(|entry| entry.title.clone()),
            ArchiveDeleteTarget::Session(index) => self
                .book
                .sessions
                .get(index)
                .map(|session| session.title.clone()),
        }
        .unwrap_or_default();
        // Report the last-session guard in the UI language; `Book` keeps the
        // same invariant as a final defense against direct callers.
        let plan = match target {
            ArchiveDeleteTarget::Workspace(index) => self.book.deletion_plan_workspace(index),
            ArchiveDeleteTarget::Node { workspace, node } => {
                self.book.deletion_plan_node(workspace, node)
            }
            ArchiveDeleteTarget::Session(index) => self.book.deletion_plan_session(index),
        };
        if !plan.is_empty() && plan.len() >= self.book.sessions.len() {
            self.status = Notice::Error(i18n::t(lang, Key::ArchiveLastSession).into());
            return;
        }
        let result = match target {
            ArchiveDeleteTarget::Workspace(index) => {
                self.book.delete_workspace(index, &mut *self.store)
            }
            ArchiveDeleteTarget::Node { workspace, node } => {
                self.book.delete_node(workspace, node, &mut *self.store)
            }
            ArchiveDeleteTarget::Session(index) => {
                self.book.delete_session(index, &mut *self.store)
            }
        };
        let deletion = match result {
            Ok(deletion) => deletion,
            Err(error) => {
                self.status = Notice::Error(error.into());
                return;
            }
        };
        self.apply_deletion(&deletion, old_active);
        if let Some(root) = old_root
            && !self
                .book
                .workspaces
                .iter()
                .any(|workspace| workspace.root.as_ref() == Some(&root))
        {
            // The deleted workspace was the only user of these caches.
            self.controls.workspace_context.remove(&root);
            self.controls.file_trees.remove(&root);
        }
        let total = deletion.sessions.len();
        self.status = match target {
            ArchiveDeleteTarget::Workspace(_) => {
                i18n::deleted_workspace(lang, &title, total).into()
            }
            ArchiveDeleteTarget::Node { .. } => i18n::deleted_node(lang, &title, total).into(),
            ArchiveDeleteTarget::Session(_) => i18n::deleted_session(lang, &title, total).into(),
        };
        if !deletion.failures.is_empty() {
            self.status = Notice::Error(i18n::delete_incomplete(lang, &deletion.failures).into());
        }
        self.persist_sessions();
        self.controls.show_more = true;
        self.controls.tab = Tab::Archive;
    }

    /// Removes all UI state keyed by the deleted sessions and threads, then
    /// remaps the indices that point into the shortened session/workspace
    /// vectors. Must run after `Book` has removed the entries and before the
    /// next frame reads `selected` or `conversations`.
    pub(crate) fn apply_deletion(&mut self, deletion: &Deletion, old_active: u64) {
        let removed: HashSet<u64> = deletion.threads.iter().copied().collect();
        for &thread in &deletion.threads {
            self.controls.jobs.cancel(thread);
            self.controls.pending.remove(&thread);
            self.controls.queues.remove(&thread);
            self.controls.drafts.remove(&thread);
            self.controls.parked.remove(&thread);
            self.controls.attachments.remove(&thread);
        }
        self.controls.collapsed_nodes.retain(|id| {
            self.book
                .workspaces
                .iter()
                .any(|workspace| workspace.nodes.iter().any(|node| node.id == *id))
        });
        if self
            .controls
            .attach_pick
            .as_ref()
            .is_some_and(|(thread, _)| removed.contains(thread))
        {
            self.controls.attach_pick = None;
        }
        if self
            .warmed_thread
            .is_some_and(|thread| removed.contains(&thread))
        {
            self.warmed_thread = None;
        }
        for &index in deletion.sessions.iter().rev() {
            if index < self.conversations.len() {
                self.conversations.remove(index);
            }
        }
        debug_assert_eq!(self.conversations.len(), self.book.sessions.len());
        // Per-tab Files tree state follows the session, so drop entries whose
        // root thread no longer exists; otherwise a recycled id could inherit
        // an unrelated tree's expansion.
        let live_threads: HashSet<u64> = self
            .book
            .sessions
            .iter()
            .filter_map(|session| session.threads.first().map(|thread| thread.id))
            .collect();
        self.controls
            .file_tree_states
            .retain(|(thread, _), _| live_threads.contains(thread));
        self.selected_chats = self
            .selected_chats
            .iter()
            .filter_map(|&index| deletion.remap_session(index))
            .collect();
        self.controls.peer = self
            .controls
            .peer
            .and_then(|index| deletion.remap_session(index));
        self.controls.collapsed_workspaces = self
            .controls
            .collapsed_workspaces
            .iter()
            .filter_map(|&index| deletion.remap_workspace(index))
            .collect();
        let pages = mem::take(&mut self.controls.memory_pages);
        self.controls.memory_pages = pages
            .into_iter()
            .filter_map(|(index, page)| deletion.remap_workspace(index).map(|index| (index, page)))
            .collect();
        self.archive_swipe = None;
        match deletion.remap_session(self.selected) {
            Some(index) => self.selected = index,
            None => {
                let next = self
                    .selected_chats
                    .iter()
                    .copied()
                    .find(|&index| self.book.is_visible(index))
                    .or_else(|| self.first_visible_session())
                    .or_else(|| (!self.book.sessions.is_empty()).then_some(0));
                if let Some(next) = next {
                    self.selected = next;
                    if removed.contains(&old_active) {
                        self.draft.clear();
                        self.draft_focused = false;
                    }
                    self.restore_draft();
                    if !self.book.sessions[next].is_workspace_session()
                        && !self.selected_chats.contains(&next)
                    {
                        self.selected_chats.push(next);
                    }
                }
            }
        }
        // Keep the persisted resume target on a session that still exists.
        if !self.book.sessions.is_empty() {
            self.book.last_session = Some(self.selected);
        }
    }
}
