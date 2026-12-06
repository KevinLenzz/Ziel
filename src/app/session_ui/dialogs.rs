use super::*;

impl Harness {
    pub(crate) fn shortcuts_tab(&mut self, ui: &mut egui::Ui, _scale: f32) {
        let lang = self.book.language;
        let conflicts = self.keymap.conflicts();
        ui.heading(i18n::t(lang, Key::ShortcutHelp));
        ui.label(i18n::t(lang, Key::ShortcutPress));
        ui.separator();
        egui::Grid::new("shortcuts-editor")
            .num_columns(3)
            .spacing([18., 6.])
            .striped(true)
            .show(ui, |ui| {
                for action in crate::keymap::Action::ALL {
                    let conflicted = conflicts
                        .iter()
                        .any(|(left, right)| *left == action || *right == action);
                    if conflicted {
                        ui.colored_label(ui.visuals().warn_fg_color, i18n::t(lang, action.label()));
                    } else {
                        ui.label(i18n::t(lang, action.label()));
                    }
                    ui.monospace(self.keymap.binding(action).label());
                    if ui.button(i18n::t(lang, Key::ShortcutRebind)).clicked() {
                        self.keymap.begin_capture(action);
                    }
                    ui.end_row();
                }
            });
        if !conflicts.is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i18n::t(lang, Key::ShortcutConflict),
            );
        }
        if self.keymap.is_capturing() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i18n::t(lang, Key::ShortcutPress),
            );
            ui.ctx().request_repaint();
        }
        if ui.button(i18n::t(lang, Key::ShortcutReset)).clicked() {
            self.keymap.reset();
        }
    }

    pub(crate) fn connect_provider(&mut self, index: usize, ctx: &egui::Context) {
        let Some(form) = self.book.model_providers.get(index) else {
            return;
        };
        let endpoint = match form.endpoint() {
            Ok(endpoint) => endpoint,
            Err(error) => {
                self.status = error.into();
                return;
            }
        };
        let id = endpoint.id().to_owned();
        if self.book.model_provider(&id).is_none() {
            self.status =
                Notice::Error(i18n::t(self.book.language, Key::ModelEndpointDuplicate).into());
            return;
        }
        let (send, receive) = mpsc::channel();
        let repaint = ctx.clone();
        endpoint.discover(move |result| {
            let _ = send.send(result);
            repaint.request_repaint();
        });
        self.controls.discoveries.insert(id, receive);
        self.status = "正在获取模型目录…".into();
        ctx.request_repaint();
    }

    pub(crate) fn session_dialog(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let Some(mut dialog) = self.controls.dialog.take() else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_folder_pick(&mut dialog);
        let lang = self.book.language;
        let header = match &dialog {
            Dialog::NewSession { .. } => i18n::t(lang, Key::NewSession),
            Dialog::NewNode(_) => i18n::t(lang, Key::NewNode),
            Dialog::NewWorkspace { .. } => i18n::t(lang, Key::NewWorkspace),
            Dialog::Merge { .. } => i18n::t(lang, Key::Merge),
            Dialog::DeleteArchived { target } => match target {
                ArchiveDeleteTarget::Workspace(_) => {
                    i18n::t(lang, Key::ArchiveDeleteWorkspaceTitle)
                }
                ArchiveDeleteTarget::Node { .. } => i18n::t(lang, Key::ArchiveDeleteNodeTitle),
                ArchiveDeleteTarget::Session(_) => i18n::t(lang, Key::ArchiveDeleteSessionTitle),
            },
            Dialog::Manage => i18n::t(lang, Key::Manage),
            Dialog::StorageReset => i18n::t(lang, Key::StorageResetTitle),
            Dialog::PickView { .. } => i18n::t(lang, Key::PickView),
        };
        let storage_reset = matches!(dialog, Dialog::StorageReset);
        let output = egui::Modal::new(ui.scope_id().with(header)).show(ui.ctx(), |ui| {
            roomy_style(ui.style_mut(), art.scale);
            ui.heading(header);
            let action = match &mut dialog {
                Dialog::NewSession {
                    workspace,
                    node,
                    title,
                } => {
                    let container = &self.book.workspaces[*workspace];
                    let node_info = self.book.node(*workspace, *node).cloned();
                    let owner = match &node_info {
                        Some(node) => format!("{} / {}", container.title, node.title),
                        None => container.title.clone(),
                    };
                    ui.label(format!("{}：{owner}", i18n::t(lang, Key::Ownership)));
                    let title_edit =
                        ui.add(egui::TextEdit::singleline(title).hint_text("会话名称（可留空）"));
                    let title_edit = title_edit.accessible_name("会话名称（可留空）");
                    clipboard::edit_menu(&title_edit, art.scale);
                    if *workspace == CHAT_CONTAINER {
                        ui.button(i18n::t(lang, Key::CreateChatSession))
                            .clicked()
                            .then_some(DialogAction::Confirm)
                    } else if node_info.as_ref().is_some_and(|node| node.repo) {
                        self.worktree_choice(ui, container, node_info.as_ref())
                    } else {
                        ui.button(i18n::t(lang, Key::CreateSession))
                            .clicked()
                            .then_some(DialogAction::Confirm)
                    }
                }
                Dialog::NewNode(draft) => self.new_node_ui(ui, draft, art.scale),
                Dialog::NewWorkspace { title, path, error } => {
                    let title_edit =
                        ui.add(egui::TextEdit::singleline(title).hint_text("工作区名称（必填）"));
                    let title_edit = title_edit.accessible_name("工作区名称（必填）");
                    clipboard::edit_menu(&title_edit, art.scale);
                    if session_worktree::available() {
                        labeled_row(ui, button_row_height(ui), |ui| {
                            let path_edit = ui.add(
                                egui::TextEdit::singleline(path)
                                    .hint_text("本机工作区根目录（可选）"),
                            );
                            let path_edit = path_edit.accessible_name("本机工作区根目录（可选）");
                            clipboard::edit_menu(&path_edit, art.scale);
                            #[cfg(not(target_arch = "wasm32"))]
                            if ui.button(i18n::t(lang, Key::ChooseFolder)).clicked() {
                                let (send, receive) = mpsc::channel();
                                let worker = std::thread::Builder::new()
                                    .name("ziel-folder".into())
                                    .spawn(move || {
                                        let picked = rfd::FileDialog::new().pick_folder();
                                        let _ = send.send(picked);
                                    });
                                match worker {
                                    Ok(_) => self.controls.folder_pick = Some(receive),
                                    Err(spawn_error) => {
                                        *error = Some(format!(
                                            "{}：{spawn_error}",
                                            i18n::t(lang, Key::FolderPickerFailed)
                                        ));
                                    }
                                }
                            }
                        });
                    } else {
                        ui.add_enabled(
                            false,
                            egui::Button::new(i18n::t(lang, Key::ChooseFolder)),
                        );
                        ui.weak(i18n::t(lang, Key::FolderPickUnavailable));
                    }
                    if let Some(error) = error { ui.label(error.as_str()); }
                    ui.button(i18n::t(lang, Key::CreateWorkspace))
                        .clicked()
                        .then_some(DialogAction::Confirm)
                }
                Dialog::Merge { session } => {
                    ui.label(format!("将「{}」已提交的变更快进合并到创建时的目标分支。要求两份检出均干净；不会提交或推送。", self.book.sessions[*session].title));
                    ui.add_enabled(!self.git_busy(), egui::Button::new("确认快进合并")).clicked().then_some(DialogAction::Confirm)
                }
                Dialog::DeleteArchived { target } => {
                    self.delete_archived_dialog(ui, *target, lang)
                }
                Dialog::Manage => self.session_manage(ui, art.scale).then_some(DialogAction::Cancel),
                Dialog::StorageReset => {
                    ui.label(i18n::t(lang, Key::StorageResetWarning));
                    ui.add_space(6.);
                    let mut choice = None;
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t(lang, Key::StorageResetNo)).clicked() {
                            choice = Some(DialogAction::Cancel);
                        }
                        if ui.button(i18n::t(lang, Key::StorageResetYes)).clicked() {
                            choice = Some(DialogAction::DeleteStorage);
                        }
                    });
                    choice
                }
                Dialog::PickView { direction } => {
                    let side = match direction {
                        crate::panes::Direction::Left => i18n::t(lang, Key::SplitLeft),
                        crate::panes::Direction::Right => i18n::t(lang, Key::SplitRight),
                        crate::panes::Direction::Up => i18n::t(lang, Key::SplitUp),
                        crate::panes::Direction::Down => i18n::t(lang, Key::SplitDown),
                    };
                    ui.label(format!(
                        "{} · {}",
                        side,
                        i18n::t(lang, Key::PickViewHint)
                    ));
                    let mut chosen = None;
                    let mut views = vec![
                        (Key::ViewTerminal, crate::panes::PaneContent::Terminal),
                        (Key::ViewFiles, crate::panes::PaneContent::Files),
                        (Key::ViewUsage, crate::panes::PaneContent::Usage),
                        (Key::ViewBrowser, crate::panes::PaneContent::Browser),
                    ];
                    if self.book.is_repo_session(self.selected) {
                        views.insert(0, (Key::ViewDiff, crate::panes::PaneContent::Diff));
                    }
                    for (key, content) in views {
                        if ui.button(i18n::t(lang, key)).clicked() {
                            chosen = Some(DialogAction::Pick(content));
                        }
                    }
                    chosen
                }
            };
            if !storage_reset && ui.button(i18n::t(lang, Key::Cancel)).clicked() {
                Some(DialogAction::Cancel)
            } else {
                action
            }
        });
        match output.inner {
            Some(action @ (DialogAction::Confirm | DialogAction::CreateWithWorktree)) => {
                match dialog {
                    Dialog::NewSession {
                        workspace,
                        node,
                        title,
                    } => self.create_session(
                        workspace,
                        node,
                        title,
                        matches!(action, DialogAction::CreateWithWorktree),
                        ui.ctx(),
                    ),
                    Dialog::NewNode(_) => {}
                    Dialog::NewWorkspace { title, path, .. } => {
                        if let Err(error) = self.add_workspace(&title, &path) {
                            self.controls.dialog = Some(Dialog::NewWorkspace {
                                title,
                                path,
                                error: Some(error),
                            });
                        }
                        ui.ctx().request_repaint();
                    }
                    Dialog::Merge { session } => self.merge_worktree(session, ui.ctx()),
                    Dialog::DeleteArchived { target } => self.delete_archived(target),
                    Dialog::Manage => {}
                    Dialog::StorageReset => {}
                    Dialog::PickView { .. } => {}
                }
            }
            Some(DialogAction::DeleteStorage) => {
                self.reset_storage();
                ui.ctx().request_repaint();
            }
            Some(DialogAction::Pick(content)) => {
                if let Dialog::PickView { direction } = dialog
                    && !self
                        .panes
                        .split_focused(direction, content, self.pane_bounds)
                {
                    self.status = i18n::t(lang, Key::PaneTooSmall).into();
                }
                ui.ctx().request_repaint();
            }
            None if !output.should_close() => self.controls.dialog = Some(dialog),
            _ => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // Stop polling a picker whose dialog has been dismissed.
                    self.controls.folder_pick = None;
                }
            }
        }
    }

    /// Native folder picker results arrive on a worker thread, so the modal never
    /// blocks the UI while the desktop portal is open.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_folder_pick(&mut self, dialog: &mut Dialog) {
        let Some(receive) = self.controls.folder_pick.take() else {
            return;
        };
        match receive.try_recv() {
            Ok(Some(path)) => {
                if let Dialog::NewWorkspace { path: field, .. } = dialog {
                    *field = path.display().to_string();
                }
            }
            Ok(None) => {}
            Err(mpsc::TryRecvError::Empty) => self.controls.folder_pick = Some(receive),
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
    }

    pub(crate) fn new_node_ui(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut NodeDraft,
        scale: f32,
    ) -> Option<DialogAction> {
        let lang = self.book.language;
        let workspace = self.book.workspaces[draft.workspace].title.clone();
        let mut fill = None;
        let mut remove = None;
        let mut add_template = false;
        // The form can exceed a short window once the prompt and the custom
        // template editor are open; keep the primary action outside the scroll
        // region so it is always reachable.
        egui::ScrollArea::vertical()
            .id_salt("new-node-form")
            .max_height((ui.ctx().viewport_rect().height() * 0.62).max(200.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(format!("{}：{workspace}", i18n::t(lang, Key::Ownership)));
                labeled_input(ui, i18n::t(lang, Key::NodeName), |ui, label_id| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut draft.title)
                            .hint_text(i18n::t(lang, Key::NodeNameHint)),
                    );
                    let edit = edit.labelled_by(label_id);
                    clipboard::edit_menu(&edit, scale);
                });
                labeled_input(ui, i18n::t(lang, Key::NodeFolder), |ui, label_id| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut draft.folder)
                            .hint_text(i18n::t(lang, Key::NodeFolderHint)),
                    );
                    let edit = edit.labelled_by(label_id);
                    clipboard::edit_menu(&edit, scale);
                });
                labeled_input(ui, i18n::t(lang, Key::NodePrompt), |ui, label_id| {
                    let edit = ui.add(
                        egui::TextEdit::multiline(&mut draft.prompt)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text(i18n::t(lang, Key::NodePromptHint)),
                    );
                    let edit = edit.labelled_by(label_id);
                    clipboard::edit_menu(&edit, scale);
                });
                ui.checkbox(&mut draft.repo, i18n::t(lang, Key::NodeRepo));
                ui.weak(i18n::t(lang, Key::NodeRepoHint));

                ui.separator();
                ui.label(i18n::t(lang, Key::NodeTemplateTitle));
                ui.weak(i18n::t(lang, Key::NodeTemplateHint));
                if ui
                    .button(REPO_NODE_TEMPLATE_NAME)
                    .on_hover_text(i18n::t(lang, Key::NodeTemplateBuiltinHint))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    let prompt = match lang {
                        Lang::Zh => Prompt::RepoNodeZh,
                        Lang::En => Prompt::RepoNodeEn,
                    };
                    fill = Some((self.book.prompts.get(prompt).to_owned(), true));
                }
                for (index, template) in self.book.node_templates.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(&template.name)
                            .on_hover_text(&template.prompt)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            fill = Some((template.prompt.clone(), false));
                        }
                        if ui
                            .button(i18n::t(lang, Key::NodeTemplateDelete))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            remove = Some(index);
                        }
                    });
                }
                if let Some((prompt, repo)) = fill.take() {
                    draft.prompt = prompt;
                    if repo {
                        draft.repo = true;
                    }
                }
                ui.separator();
                ui.strong(i18n::t(lang, Key::NodeTemplateAddTitle));
                labeled_input(ui, i18n::t(lang, Key::NodeTemplateName), |ui, label_id| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut draft.template_name)
                            .hint_text(i18n::t(lang, Key::NodeTemplateNameHint)),
                    );
                    edit.labelled_by(label_id);
                });
                labeled_input(
                    ui,
                    i18n::t(lang, Key::NodeTemplatePrompt),
                    |ui, label_id| {
                        let edit = ui.add(
                            egui::TextEdit::multiline(&mut draft.template_prompt)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text(i18n::t(lang, Key::NodeTemplatePromptHint)),
                        );
                        edit.labelled_by(label_id);
                    },
                );
                if ui.button(i18n::t(lang, Key::NodeTemplateAdd)).clicked() {
                    add_template = true;
                }
                if let Some(error) = &draft.template_error {
                    ui.colored_label(ui.visuals().warn_fg_color, error);
                }
            });
        if let Some(index) = remove {
            self.book.node_templates.remove(index);
            self.persist_sessions();
        }
        if add_template {
            let name = draft.template_name.trim();
            let prompt = draft.template_prompt.trim();
            let duplicate = name.eq_ignore_ascii_case(REPO_NODE_TEMPLATE_NAME)
                || self
                    .book
                    .node_templates
                    .iter()
                    .any(|template| template.name.trim().to_lowercase() == name.to_lowercase());
            draft.template_error = if name.is_empty() || prompt.is_empty() {
                Some(i18n::t(lang, Key::NodeTemplateRequired).into())
            } else if duplicate {
                Some(i18n::t(lang, Key::NodeTemplateDuplicate).into())
            } else {
                None
            };
            if draft.template_error.is_none() {
                self.book.node_templates.push(NodeTemplate {
                    name: name.into(),
                    prompt: prompt.into(),
                });
                draft.template_name.clear();
                draft.template_prompt.clear();
                self.persist_sessions();
            }
        }
        if let Some(error) = &draft.error {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
        if ui
            .button(i18n::t(lang, Key::CreateNode))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            && self.create_node(draft, ui.ctx())
        {
            return Some(DialogAction::Cancel);
        }
        None
    }

    pub(crate) fn create_node(&mut self, draft: &mut NodeDraft, ctx: &egui::Context) -> bool {
        let lang = self.book.language;
        match self.book.add_node(
            draft.workspace,
            &draft.title,
            &draft.folder,
            &draft.prompt,
            draft.repo,
        ) {
            Ok(_) => {
                self.status = i18n::t(lang, Key::NodeCreated).into();
                self.persist_sessions();
                ctx.request_repaint();
                true
            }
            Err(error) => {
                draft.error = Some(node_error_message(lang, error));
                false
            }
        }
    }

    pub(crate) fn worktree_choice(
        &self,
        ui: &mut egui::Ui,
        workspace: &Workspace,
        node: Option<&Node>,
    ) -> Option<DialogAction> {
        let folder = node.map(|node| node.folder.trim()).unwrap_or(".");
        ui.label(format!(
            "是否为这次会话创建独立 Git worktree？（节点：{} · {folder}）",
            node.map_or("", |node| node.title.as_str())
        ));
        if !session_worktree::available() {
            ui.weak("Web 无法创建本机 Git worktree，可以创建不带 worktree 的节点会话。");
        } else if workspace.root.is_none() {
            ui.weak("此工作区没有关联本机目录。");
        }
        let can_create =
            session_worktree::available() && workspace.root.is_some() && !self.git_busy();
        let create = ui
            .add_enabled(can_create, egui::Button::new("创建独立 worktree"))
            .clicked();
        let skip = ui.button("不创建 worktree").clicked();
        if create {
            Some(DialogAction::CreateWithWorktree)
        } else {
            skip.then_some(DialogAction::Confirm)
        }
    }

    /// Base directory used for a node's Git worktrees. A node folder is
    /// relative to the workspace root, so `Repo` at `crates/core` works both
    /// when the workspace root is a container and when it is the repo itself
    /// (Git resolves the actual repository from the subdirectory).
    pub(crate) fn repo_root(&self, index: usize) -> Option<PathBuf> {
        let session = self.book.sessions.get(index)?;
        let node = self.book.session_node(index)?;
        if !node.repo {
            return None;
        }
        let base = self.book.workspaces[session.workspace].root.as_ref()?;
        let folder = node.folder.trim();
        Some(if folder.is_empty() || folder == "." {
            base.clone()
        } else {
            base.join(folder)
        })
    }

    pub(crate) fn create_session(
        &mut self,
        workspace: usize,
        node: Option<u64>,
        title: String,
        with_tree: bool,
        ctx: &egui::Context,
    ) {
        ctx.request_repaint();
        let root = if with_tree {
            if workspace == CHAT_CONTAINER
                || !self.book.is_repo_node(workspace, node)
                || !session_worktree::available()
                || self.git_busy()
            {
                self.status = "当前会话不是 Git 仓库节点，不能创建 worktree".into();
                return;
            }
            let Some(root) = self
                .book
                .node(workspace, node)
                .and_then(|_| self.repo_root_for(workspace, node))
            else {
                self.status = "此工作区没有关联本机目录".into();
                return;
            };
            Some(root)
        } else {
            None
        };
        let id = match self.book.reserve(&mut *self.store) {
            Ok(id) => id,
            Err(error) => {
                self.status = error.into();
                return;
            }
        };
        let title = if title.trim().is_empty() {
            format!("新会话 {id}")
        } else {
            title.trim().into()
        };
        if let Some(root) = root {
            #[cfg(not(target_arch = "wasm32"))]
            self.start_git(ctx, move || {
                session_worktree::create(&root, id).map(|tree| GitResult::Created {
                    workspace,
                    node,
                    title,
                    id,
                    tree,
                })
            });
            #[cfg(target_arch = "wasm32")]
            if let Err(error) = session_worktree::create(&root, id) {
                self.status = error.into();
            }
        } else {
            self.finish_create(workspace, node, title, id, None);
        }
    }

    /// Resolve a repo node's base directory without requiring a selected
    /// session. Mirrors [`Self::repo_root`] for the creation path.
    pub(crate) fn repo_root_for(&self, workspace: usize, node: Option<u64>) -> Option<PathBuf> {
        let node = self.book.node(workspace, node)?;
        if !node.repo {
            return None;
        }
        let base = self.book.workspaces.get(workspace)?.root.as_ref()?;
        let folder = node.folder.trim();
        Some(if folder.is_empty() || folder == "." {
            base.clone()
        } else {
            base.join(folder)
        })
    }

    pub(crate) fn finish_create(
        &mut self,
        workspace: usize,
        node: Option<u64>,
        title: String,
        id: u64,
        tree: Option<session_worktree::Worktree>,
    ) {
        let index = self.book.create(workspace, node, title, id, tree);
        self.conversations.push(Conversation::default());
        self.choose_chat(index, false);
        self.controls.show_more = false;
        self.status = "已创建会话".into();
        self.persist_sessions();
    }

    pub(crate) fn merge_worktree(&mut self, index: usize, ctx: &egui::Context) {
        ctx.request_repaint();
        let s = &self.book.sessions[index];
        let Some(tree) = s
            .worktree
            .as_ref()
            .filter(|_| self.book.is_repo_session(index))
            .cloned()
        else {
            return;
        };
        let Some(root) = self.repo_root(index) else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.start_git(ctx, move || {
            session_worktree::merge(&root, &tree).map(|()| GitResult::Merged)
        });
        #[cfg(target_arch = "wasm32")]
        if let Err(error) = session_worktree::merge(&root, &tree) {
            self.status = error.into();
        }
    }

    pub(crate) fn git_busy(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.controls.git.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start_git(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<GitResult, String> + Send + 'static,
    ) {
        if self.git_busy() {
            return;
        }
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("ziel-worktree".into())
            .spawn(move || {
                let _ = send.send(work());
                ctx.request_repaint();
            }) {
            Ok(_) => {
                self.controls.git = Some(receive);
                self.status = "正在执行 Git 操作…".into();
            }
            Err(error) => self.status = format!("无法启动 Git 操作：{error}").into(),
        }
    }

    /// Native shell approval. The request is removed from the slot only after
    /// the user chooses; closing the modal or pressing Escape denies once.
    pub(crate) fn approval_dialog(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let Some(request) = self.controls.approval.take() else {
            return;
        };
        let lang = self.book.language;
        let mut decision = None;
        egui::Modal::new(ui.scope_id().with("approval-dialog")).show(ui.ctx(), |ui| {
            roomy_style(ui.style_mut(), art.scale);
            ui.heading(i18n::t(lang, Key::ApprovalTitle));
            ui.label(i18n::t(lang, Key::ApprovalHint));
            ui.separator();
            ui.strong(i18n::t(lang, Key::ApprovalCommand));
            egui::ScrollArea::vertical()
                .id_salt("approval-command")
                .max_height(160. * art.scale)
                .show(ui, |ui| {
                    ui.monospace(&request.command);
                });
            ui.weak(format!(
                "{}: {}",
                i18n::t(lang, Key::ApprovalCwd),
                request.cwd
            ));
            ui.horizontal(|ui| {
                if ui
                    .button(i18n::t(lang, Key::ApprovalAllow))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    decision = Some(true);
                }
                if ui
                    .button(i18n::t(lang, Key::ApprovalDeny))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    decision = Some(false);
                }
            });
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                decision = Some(false);
            }
        });
        match decision {
            Some(allow) => {
                let _ = request.reply.send(allow);
            }
            // Keep the request alive if the user clicked outside the modal
            // without deciding; the worker's timeout remains the backstop.
            None => self.controls.approval = Some(request),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_git(&mut self) {
        let Some(receive) = &self.controls.git else {
            return;
        };
        let result = match receive.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Git 操作意外中止".into()),
        };
        self.controls.git = None;
        match result {
            Ok(GitResult::Created {
                workspace,
                node,
                title,
                id,
                tree,
            }) => self.finish_create(workspace, node, title, id, Some(tree)),
            Ok(GitResult::Merged) => self.status = "worktree 已快进合并".into(),
            Err(error) => self.status = error.into(),
        }
    }
}
