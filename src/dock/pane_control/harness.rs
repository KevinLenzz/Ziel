use super::*;

impl Harness {
    /// Executes pane requests from every running model on the UI thread. Called
    /// before the dock draws, so an open/move is visible in the same frame.
    pub(crate) fn poll_pane_control(&mut self) {
        for request in self.pane_control.drain() {
            let Request { action, reply } = request;
            if reply.is_canceled() {
                continue;
            }
            let result = self.run_pane_action(action);
            let _ = reply.send(result);
        }
    }

    pub(crate) fn run_pane_action(&mut self, action: Action) -> Result<String, String> {
        match action {
            Action::List => Ok(self.pane_report()),
            Action::Read { pane, max_chars } => self.read_pane(pane, max_chars),
            Action::Input { pane, text, submit } => self.input_terminal(pane, &text, submit),
            Action::Open {
                view,
                target,
                placement,
            } => self.open_pane(view, target, placement),
            Action::Close { pane } => self.close_pane(pane),
            Action::SetView { pane, view } => self.set_pane_view(pane, view),
            Action::Focus { pane } => self.focus_pane(pane),
            Action::Move {
                pane,
                target,
                direction,
            } => self.move_pane(pane, target, direction),
        }
    }

    fn resolve_pane(&self, pane: Option<u64>) -> Result<u64, String> {
        pane.or_else(|| self.panes.focused_id())
            .ok_or_else(|| "没有焦点 pane；请先调用 list 获取 pane id".into())
    }

    fn pane_report(&self) -> String {
        let leaves = self.panes.layout();
        let area = self.pane_bounds;
        let mut out = String::from(
            "Ziel pane 布局（逻辑坐标，原点为分屏区左上角；一个物理 pane 可含多个标签页）：\n",
        );
        if leaves.is_empty() {
            out.push_str("（当前没有 pane）\n");
        }
        for (index, leaf) in leaves.iter().enumerate() {
            let geometry = leaf.rect.map_or_else(
                || "位置尚未绘制".to_owned(),
                |rect| describe_rect(rect, area),
            );
            let _ = writeln!(
                out,
                "- 物理 pane {}：{geometry}，{} 个标签页{}",
                index + 1,
                leaf.tabs.len(),
                if leaf.focused { "，焦点" } else { "" }
            );
            for tab in &leaf.tabs {
                let _ = writeln!(
                    out,
                    "  - id={} view={} 「{}」{}",
                    tab.id,
                    view_name(&tab.content),
                    self.tab_title(tab),
                    if tab.active { " 当前标签" } else { "" }
                );
            }
        }
        match self.panes.focused_id() {
            Some(id) => {
                let _ = writeln!(out, "焦点标签页：id={id}");
            }
            None => out.push_str("焦点标签页：无\n"),
        }
        out.push_str(
            "主对话 pane 受保护：不能新增第二个主对话，也不能关闭、替换或移动现有主对话标签页。",
        );
        out
    }

    fn tab_title(&self, tab: &PaneTabSummary) -> String {
        match &tab.content {
            PaneContent::Conversation => self.book.sessions[self.selected].title.clone(),
            PaneContent::Diff => "Git Diff".into(),
            PaneContent::Usage => "用量".into(),
            PaneContent::Terminal => self.terminal_drafts.get(&tab.id).map_or_else(
                || "本地终端".to_owned(),
                |draft| {
                    if draft.remote {
                        format!("远程终端 {}", draft.url)
                    } else {
                        "本地终端".into()
                    }
                },
            ),
            PaneContent::Files => self.workspace_root(self.selected).map_or_else(
                || "文件树".to_owned(),
                |root| format!("文件树 {}", root.display()),
            ),
            PaneContent::Browser => crate::pane_content_title(self, &tab.content),
            PaneContent::Markdown(path) | PaneContent::Editor(path) => {
                path.file_name().and_then(|name| name.to_str()).map_or_else(
                    || path.to_string_lossy().into_owned(),
                    |name| name.to_owned(),
                )
            }
            PaneContent::AdapterScript(script) => script
                .source(&self.book)
                .map_or_else(|| format!("{script:?}"), |(name, _)| name.to_owned()),
            PaneContent::PromptEditor(_) => "私有设置编辑器".into(),
            PaneContent::WebGuide => "联网适配器指南".into(),
            PaneContent::VoiceGuide => "语音适配器指南".into(),
            PaneContent::ImageGuide => "图片适配器指南".into(),
            PaneContent::DocGuide => "文档适配器指南".into(),
        }
    }

    /// Writes model text into an existing terminal tab. The live session is
    /// created only when the tab has been rendered, so opening and typing in
    /// the same frame returns a retryable message instead of starting a PTY.
    fn input_terminal(
        &mut self,
        pane: Option<u64>,
        text: &str,
        submit: bool,
    ) -> Result<String, String> {
        let id = self.resolve_pane(pane)?;
        let content = self
            .panes
            .content_of(id)
            .ok_or_else(|| format!("pane id={id} 不存在"))?;
        if content != PaneContent::Terminal {
            return Err(format!(
                "input 只适用于 terminal，pane id={id} 是 {}",
                view_name(&content)
            ));
        }
        let session = self
            .terminals
            .get_mut(&id)
            .ok_or_else(|| "终端视图已打开，但连接尚未建立；请等待终端渲染后重试".to_owned())?;
        session.send_input(text, submit)?;
        let suffix = if submit {
            "，已按 Enter 提交"
        } else {
            "，未按 Enter"
        };
        Ok(format!(
            "已向 pane id={id} 的终端写入 {} 字节{suffix}。终端输出会异步到达，请稍后用 read 查看。",
            text.len()
        ))
    }

    fn read_pane(&mut self, pane: Option<u64>, max_chars: usize) -> Result<String, String> {
        let id = self.resolve_pane(pane)?;
        let content = self
            .panes
            .content_of(id)
            .ok_or_else(|| format!("pane id={id} 不存在"))?;
        let text = match &content {
            PaneContent::Conversation => {
                let session = &self.book.sessions[self.selected];
                format!(
                    "当前展示会话「{}」，已加载 {} 对问答。主对话正文已在本轮上下文中，这里不重复注入；如需回答关于它的内容，请结合上下文。",
                    session.title,
                    self.conversations
                        .get(self.selected)
                        .map_or(0, |conversation| conversation.pairs.len())
                )
            }
            PaneContent::Markdown(path) => match self.markdown_docs.get(path) {
                Some(Ok(text)) => text.clone(),
                Some(Err(error)) => return Err(error.clone()),
                None => return Err("该 Markdown 视图的内容尚未加载；请关闭后重新打开".into()),
            },
            PaneContent::Editor(path) => match self.editor_docs.get(path) {
                Some(Ok(doc)) => doc.text.clone(),
                Some(Err(error)) => return Err(error.clone()),
                None => return Err("该编辑器视图的内容尚未加载；请关闭后重新打开".into()),
            },
            PaneContent::AdapterScript(script) => self
                .script_docs
                .get(script)
                .map(|doc| doc.text.clone())
                .or_else(|| {
                    script
                        .source(&self.book)
                        .map(|(_, script)| script.to_owned())
                })
                .ok_or_else(|| "适配脚本不存在（提供方可能已被删除）".to_owned())?,
            PaneContent::PromptEditor(_) => return Err("不能读取私有设置编辑器的内容".into()),
            PaneContent::Terminal => match self.terminals.get_mut(&id) {
                Some(session) => session.visible_text()?,
                None => "终端视图已打开，但连接尚未建立；请稍候再读取。".into(),
            },
            PaneContent::Files => self.describe_files(),
            PaneContent::Browser => return Err("不能读取浏览器标签页的地址或网页内容".into()),
            PaneContent::Diff => self.describe_diff(),
            PaneContent::Usage => "用量视图（当前为演示占位，尚未接入真实计费数据）。".into(),
            PaneContent::WebGuide => crate::websearch::ADAPTER_GUIDE.into(),
            PaneContent::VoiceGuide => crate::voice::VOICE_GUIDE.into(),
            PaneContent::ImageGuide => crate::vision::ADAPTER_GUIDE.into(),
            PaneContent::DocGuide => crate::documents::ADAPTER_GUIDE.into(),
        };
        Ok(format!(
            "pane id={id}（{}）内容（最多 {max_chars} 字符）：\n{}",
            view_name(&content),
            clip(&text, max_chars)
        ))
    }

    fn describe_files(&mut self) -> String {
        let Some(root) = self.workspace_root(self.selected) else {
            return "文件树视图：当前会话没有可用的工作区根目录（浏览器版无本机文件系统）。".into();
        };
        self.ensure_file_tree(&root);
        let mut out = format!("文件树视图，根目录 {}：", root.display());
        match self.controls.file_trees.get(&root) {
            Some(Ok(tree)) => {
                let mut names = Vec::new();
                for child in tree.children.iter().take(60) {
                    names.push(format!(
                        "{}{}",
                        child.name,
                        if child.is_dir { "/" } else { "" }
                    ));
                }
                if names.is_empty() {
                    out.push_str("\n（根目录为空）");
                } else {
                    let _ = write!(out, "\n{}", names.join("  "));
                    if tree.children.len() > 60 {
                        let _ = write!(out, "\n…（共 {} 个直接子项）", tree.children.len());
                    }
                }
            }
            Some(Err(error)) => {
                let _ = write!(out, "\n无法扫描：{error}");
            }
            None => out.push_str("\n尚未扫描"),
        }
        out
    }

    fn describe_diff(&self) -> String {
        let session = &self.book.sessions[self.selected];
        if !self.book.is_repo_session(self.selected) {
            return "Diff 视图：当前会话不是 Repo Node，视图会显示不可用提示。".into();
        }
        match &session.worktree {
            Some(worktree) => format!(
                "Diff 视图：Repo Node「{}」的独立 worktree，分支 {}，路径 {}。",
                session.title,
                worktree.branch,
                worktree.path.display()
            ),
            None => format!(
                "Diff 视图：Repo Node「{}」当前没有独立 worktree，显示仓库内的变更。",
                session.title
            ),
        }
    }

    fn open_pane(
        &mut self,
        view: ViewSpec,
        target: Option<u64>,
        placement: Placement,
    ) -> Result<String, String> {
        let content = self.prepare_view(view)?;
        // Only identity-scoped views reuse a tab. Type views may be opened as
        // many times as the layout allows; the conversation stays unique.
        if content.reuses_existing_tab()
            && let Some(id) = self.panes.find_view(&content)
        {
            self.panes.focus(id);
            self.controls.show_more = false;
            return Ok(format!(
                "该视图已存在，已聚焦 pane id={id}。\n{}",
                self.pane_report()
            ));
        }
        // Guides need the full width; joining the target leaf as a tab is the
        // documented behavior for documentation views.
        let placement = if content.opens_full_width() {
            Placement::Tab
        } else {
            placement
        };
        let id = match placement {
            Placement::Tab => self.panes.open_tab_at(content.clone(), target)?,
            Placement::Split(direction) => {
                self.panes
                    .split_at(content.clone(), target, direction, self.pane_bounds)?
            }
            Placement::Auto => {
                let mut opened = None;
                for direction in [
                    Direction::Right,
                    Direction::Down,
                    Direction::Up,
                    Direction::Left,
                ] {
                    if let Ok(id) =
                        self.panes
                            .split_at(content.clone(), target, direction, self.pane_bounds)
                    {
                        opened = Some(id);
                        break;
                    }
                }
                match opened {
                    Some(id) => id,
                    None => self.panes.open_tab_at(content.clone(), target)?,
                }
            }
        };
        self.controls.show_more = false;
        Ok(format!(
            "已打开 pane id={id}（{}）。\n{}",
            view_name(&content),
            self.pane_report()
        ))
    }

    fn prepare_view(&mut self, view: ViewSpec) -> Result<PaneContent, String> {
        let lang = self.book.language;
        match view {
            ViewSpec::Diff => {
                if !self.book.is_repo_session(self.selected) {
                    return Err("Diff 视图只属于 Repo Node 会话；当前会话不是 Repo Node".into());
                }
                Ok(PaneContent::Diff)
            }
            ViewSpec::Usage => Ok(PaneContent::Usage),
            ViewSpec::Terminal => Ok(PaneContent::Terminal),
            ViewSpec::Files => Ok(PaneContent::Files),
            ViewSpec::Markdown(relative) => {
                let as_string = relative.to_string_lossy();
                if !crate::is_markdown(&as_string) {
                    return Err(format!("「{as_string}」不是 Markdown；请改用 editor 视图"));
                }
                let root = self
                    .workspace_root(self.selected)
                    .ok_or_else(|| "当前会话没有可用的工作区根目录".to_owned())?;
                let path = root.join(relative);
                if !self.markdown_docs.contains_key(&path) {
                    let text = crate::read_markdown(&root, &path, lang)?;
                    self.markdown_docs.insert(path.clone(), Ok(text));
                }
                Ok(PaneContent::Markdown(path))
            }
            ViewSpec::Editor(relative) => {
                if crate::is_markdown(&relative.to_string_lossy()) {
                    return Err("Markdown 文件请使用 markdown 视图".into());
                }
                let root = self
                    .workspace_root(self.selected)
                    .ok_or_else(|| "当前会话没有可用的工作区根目录".to_owned())?;
                let path = root.join(relative);
                if !self.editor_docs.contains_key(&path) {
                    let doc = crate::editor::read(&root, &path, lang)?;
                    self.editor_docs.insert(path.clone(), Ok(doc));
                }
                Ok(PaneContent::Editor(path))
            }
            ViewSpec::Adapter(script) => {
                let Some((_, saved)) = script.source(&self.book) else {
                    return Err("适配器不存在（提供方可能已被删除）".into());
                };
                self.script_docs.entry(script).or_insert_with(|| {
                    crate::editor::EditorDoc::new(Path::new("adapter.rhai"), saved.to_owned())
                });
                Ok(PaneContent::AdapterScript(script))
            }
            ViewSpec::Guide(guide) => Ok(match guide {
                Guide::Web => PaneContent::WebGuide,
                Guide::Voice => PaneContent::VoiceGuide,
                Guide::Image => PaneContent::ImageGuide,
                Guide::Document => PaneContent::DocGuide,
            }),
        }
    }

    fn close_pane(&mut self, pane: Option<u64>) -> Result<String, String> {
        let id = self.resolve_pane(pane)?;
        if matches!(
            self.panes.content_of(id),
            Some(PaneContent::PromptEditor(_))
        ) {
            return Err("只有用户可以关闭私有设置编辑器".into());
        }
        let content = self.close_pane_tab(id)?;
        self.controls.show_more = false;
        Ok(format!(
            "已关闭 pane id={id}（{}）。\n{}",
            view_name(&content),
            self.pane_report()
        ))
    }

    /// Closes one tab and releases its view caches. Shared with Ctrl+W so the
    /// shortcut and the model cannot drift apart. The conversation tab is
    /// always refused.
    pub(crate) fn close_pane_tab(&mut self, id: u64) -> Result<PaneContent, String> {
        let content = self
            .panes
            .content_of(id)
            .ok_or_else(|| format!("pane id={id} 不存在"))?;
        if content.is_conversation() {
            return Err("主对话 pane 受保护，不能被关闭".into());
        }
        if !self.panes.close(id) {
            return Err(format!("无法关闭 pane id={id}"));
        }
        self.release_tab_state(id, &content);
        Ok(content)
    }

    fn set_pane_view(&mut self, pane: Option<u64>, view: ViewSpec) -> Result<String, String> {
        let id = self.resolve_pane(pane)?;
        let previous = self
            .panes
            .content_of(id)
            .ok_or_else(|| format!("pane id={id} 不存在"))?;
        if previous.is_conversation() {
            return Err("主对话 pane 受保护，不能替换它的视图".into());
        }
        if matches!(previous, PaneContent::PromptEditor(_)) {
            return Err("只有用户可以替换私有设置编辑器".into());
        }
        let content = self.prepare_view(view)?;
        if previous == content {
            self.panes.focus(id);
            return Ok(format!("pane id={id} 已经是 {} 视图", view_name(&content)));
        }
        // Another tab may already show this view; duplicates are allowed. The
        // per-view cache is released only when the last tab showing it closes.
        if !self.panes.replace_content(id, content.clone()) {
            return Err(format!("无法更新 pane id={id}"));
        }
        self.release_tab_state(id, &previous);
        self.controls.show_more = false;
        Ok(format!(
            "已把 pane id={id} 从 {} 改为 {}。\n{}",
            view_name(&previous),
            view_name(&content),
            self.pane_report()
        ))
    }

    fn focus_pane(&mut self, pane: Option<u64>) -> Result<String, String> {
        let id = self.resolve_pane(pane)?;
        if !self.panes.focus(id) {
            return Err(format!("pane id={id} 不存在"));
        }
        self.controls.show_more = false;
        Ok(format!("已聚焦 pane id={id}。\n{}", self.pane_report()))
    }

    fn move_pane(
        &mut self,
        pane: u64,
        target: u64,
        direction: Option<Direction>,
    ) -> Result<String, String> {
        self.panes.move_tab_to(pane, target, direction)?;
        self.controls.show_more = false;
        Ok(format!(
            "已把 pane id={pane} 移动到 pane id={target} 的{}。\n{}",
            match direction {
                Some(Direction::Left) => "左侧分屏",
                Some(Direction::Right) => "右侧分屏",
                Some(Direction::Up) => "上方分屏",
                Some(Direction::Down) => "下方分屏",
                None => "标签页位置",
            },
            self.pane_report()
        ))
    }

    /// Terminal and browser sessions belong to the tab id; document buffers are keyed by
    /// view. Removing the last tab for a view must drop its buffer.
    pub(crate) fn release_tab_state(&mut self, id: u64, content: &PaneContent) {
        self.browsers.remove(&id);
        self.terminals.remove(&id);
        self.terminal_drafts.remove(&id);
        if self.terminal_settings == Some(id) {
            self.terminal_settings = None;
        }
        if matches!(self.terminal_context_click, Some((clicked, _)) if clicked == id) {
            self.terminal_context_click = None;
            self.terminal_menu_fresh = false;
        }
        if self.panes.find_view(content).is_some() {
            return;
        }
        match content {
            PaneContent::Markdown(path) => {
                self.markdown_docs.remove(path);
            }
            PaneContent::Editor(path) => {
                self.editor_docs.remove(path);
            }
            PaneContent::AdapterScript(script) => {
                self.script_docs.remove(script);
            }
            PaneContent::PromptEditor(prompt) => self.release_prompt_editor(*prompt),
            _ => {}
        }
    }
}
