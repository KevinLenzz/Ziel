//! Cross-pane perception and control kernel shared by the UI and the model.
//!
//! A physical pane is a dock leaf; every tab inside it has a stable numeric id.
//! The model uses one `harness_pane` tool to list this layout, read what a
//! visible tab contains, open/close tabs, change a tab's view, focus it, or
//! move it to another leaf/position. Requests travel through [`Control`] so the
//! runtime worker never touches egui state: [`Harness::poll_pane_control`] drains
//! them on the UI thread, executes them, and replies with the result text the
//! model sees. The bus and the report/parse code are shared by native and wasm.
//!
//! The conversation tab is anchored. No action can open a second conversation
//! view or remove/replace/move the existing one, so the main pane always exists.
//! The only state this kernel changes is the pane layout and its view caches; it
//! never executes commands or writes workspace files. Prompt editors are
//! user-opened and listed generically; the model cannot read or discard drafts.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use eframe::egui::Rect;
use futures::channel::oneshot;
use serde::Deserialize;

use crate::{
    Harness, PaneContent,
    adapter_editor::AdapterScript,
    panes::{Direction, PaneTabSummary},
};

/// Maximum queued pane requests across all runs. A runaway tool loop cannot
/// build an unbounded backlog on the UI thread.
pub(super) const MAX_PENDING: usize = 64;
pub(super) const DEFAULT_READ_CHARS: usize = 12_000;
pub(super) const MAX_READ_CHARS: usize = 24_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Guide {
    Web,
    Voice,
    Image,
    Document,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ViewSpec {
    Diff,
    Usage,
    Terminal,
    Files,
    Markdown(PathBuf),
    Editor(PathBuf),
    Adapter(AdapterScript),
    Guide(Guide),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    /// Split in the first direction that fits, otherwise add a tab.
    Auto,
    Tab,
    Split(Direction),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    List,
    Read {
        pane: Option<u64>,
        max_chars: usize,
    },
    Open {
        view: ViewSpec,
        target: Option<u64>,
        placement: Placement,
    },
    Close {
        pane: Option<u64>,
    },
    SetView {
        pane: Option<u64>,
        view: ViewSpec,
    },
    Focus {
        pane: Option<u64>,
    },
    Move {
        pane: u64,
        target: u64,
        direction: Option<Direction>,
    },
}

/// Deserialized arguments of the `harness_pane` rig tool. Kept here so the
/// runtime only sees the kernel's own types.
#[derive(Debug, Deserialize)]
pub(super) struct ToolArgs {
    pub action: String,
    #[serde(default)]
    pub pane: Option<u64>,
    #[serde(default)]
    pub target: Option<u64>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub guide: Option<String>,
    #[serde(default)]
    pub adapter: Option<String>,
    #[serde(default)]
    pub adapter_id: Option<u64>,
    #[serde(default)]
    pub placement: Option<String>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub max_chars: Option<usize>,
}

impl ToolArgs {
    pub fn into_action(self) -> Result<Action, String> {
        let action = self.action.trim().to_ascii_lowercase();
        match action.as_str() {
            "list" => Ok(Action::List),
            "read" | "inspect" => Ok(Action::Read {
                pane: self.pane,
                max_chars: self
                    .max_chars
                    .unwrap_or(DEFAULT_READ_CHARS)
                    .clamp(500, MAX_READ_CHARS),
            }),
            "open" | "create" => Ok(Action::Open {
                view: self.view_spec()?,
                target: self.target,
                placement: self.placement()?,
            }),
            "close" | "delete" => Ok(Action::Close { pane: self.pane }),
            "set_view" | "update" | "change" => Ok(Action::SetView {
                pane: self.pane,
                view: self.view_spec()?,
            }),
            "focus" => Ok(Action::Focus { pane: self.pane }),
            "move" | "arrange" => {
                let pane = self
                    .pane
                    .ok_or_else(|| "move 需要 pane（要移动的标签页 id）".to_owned())?;
                let target = self
                    .target
                    .ok_or_else(|| "move 需要 target（目标标签页 id）".to_owned())?;
                Ok(Action::Move {
                    pane,
                    target,
                    direction: self.move_direction()?,
                })
            }
            other => Err(format!(
                "未知 action「{other}」；可用 list/read/open/close/set_view/focus/move"
            )),
        }
    }

    fn view_spec(&self) -> Result<ViewSpec, String> {
        let view = self
            .view
            .as_deref()
            .ok_or_else(|| "该 action 需要 view".to_owned())?
            .trim()
            .to_ascii_lowercase();
        match view.as_str() {
            "diff" => Ok(ViewSpec::Diff),
            "usage" => Ok(ViewSpec::Usage),
            "terminal" | "term" => Ok(ViewSpec::Terminal),
            "files" | "file-tree" | "tree" => Ok(ViewSpec::Files),
            "markdown" | "md" => Ok(ViewSpec::Markdown(self.relative_path()?)),
            "editor" | "code" | "text" => Ok(ViewSpec::Editor(self.relative_path()?)),
            "guide" => Ok(ViewSpec::Guide(self.guide()?)),
            "web-guide" => Ok(ViewSpec::Guide(Guide::Web)),
            "voice-guide" => Ok(ViewSpec::Guide(Guide::Voice)),
            "image-guide" => Ok(ViewSpec::Guide(Guide::Image)),
            "doc-guide" => Ok(ViewSpec::Guide(Guide::Document)),
            "adapter" | "adapter-script" | "script" => {
                let kind = self
                    .adapter
                    .as_deref()
                    .ok_or_else(|| {
                        "adapter 视图需要 adapter（web/voice/image/document）".to_owned()
                    })?
                    .trim()
                    .to_ascii_lowercase();
                let id = self
                    .adapter_id
                    .ok_or_else(|| "adapter 视图需要 adapter_id".to_owned())?;
                let script = match kind.as_str() {
                    "web" | "search" => AdapterScript::Web(id),
                    "voice" | "speech" => AdapterScript::Voice(id),
                    "image" | "vision" => AdapterScript::Image(id),
                    "document" | "doc" | "docs" => AdapterScript::Document(id),
                    other => {
                        return Err(format!(
                            "未知 adapter 类型「{other}」；可用 web/voice/image/document"
                        ));
                    }
                };
                Ok(ViewSpec::Adapter(script))
            }
            "conversation" | "chat" => {
                Err("主对话视图受保护：不能通过 open/set_view 新增、替换或移除".into())
            }
            other => Err(format!(
                "未知 view「{other}」；可用 diff/usage/terminal/files/markdown/editor/guide/adapter"
            )),
        }
    }

    fn relative_path(&self) -> Result<PathBuf, String> {
        let raw = self
            .path
            .as_deref()
            .ok_or_else(|| "markdown/editor 视图需要 path（工作区内相对路径）".to_owned())?
            .trim();
        let path = Path::new(raw);
        if raw.is_empty()
            || path.is_absolute()
            || path.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err("path 必须是工作区内的相对路径，且不能包含 ..".into());
        }
        Ok(path.to_path_buf())
    }

    fn guide(&self) -> Result<Guide, String> {
        match self
            .guide
            .as_deref()
            .ok_or_else(|| "guide 视图需要 guide（web/voice/image/doc）".to_owned())?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "web" | "search" => Ok(Guide::Web),
            "voice" | "speech" => Ok(Guide::Voice),
            "image" | "vision" => Ok(Guide::Image),
            "doc" | "document" | "docs" => Ok(Guide::Document),
            other => Err(format!("未知 guide「{other}」；可用 web/voice/image/doc")),
        }
    }

    fn placement(&self) -> Result<Placement, String> {
        match self
            .placement
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            None if self.direction.is_none() => Ok(Placement::Auto),
            None => Ok(Placement::Split(self.direction()?)),
            Some("auto") => Ok(Placement::Auto),
            Some("tab") | Some("append") => Ok(Placement::Tab),
            Some("split") => Ok(Placement::Split(
                self.direction
                    .as_deref()
                    .map_or(Ok(Direction::Right), parse_direction)?,
            )),
            Some(other) => Err(format!("未知 placement「{other}」；可用 auto/tab/split")),
        }
    }

    fn direction(&self) -> Result<Direction, String> {
        self.direction
            .as_deref()
            .ok_or_else(|| "分屏需要 direction（left/right/up/down）".to_owned())
            .and_then(parse_direction)
    }

    fn move_direction(&self) -> Result<Option<Direction>, String> {
        match self
            .placement
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("tab") | Some("append") => Ok(None),
            Some("split") => Ok(Some(
                self.direction
                    .as_deref()
                    .map_or(Ok(Direction::Right), parse_direction)?,
            )),
            None => match self.direction.as_deref() {
                Some(direction) => Ok(Some(parse_direction(direction)?)),
                None => Ok(None),
            },
            Some(other) => Err(format!("未知 placement「{other}」；move 可用 tab/split")),
        }
    }
}

fn parse_direction(value: &str) -> Result<Direction, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Ok(Direction::Left),
        "right" => Ok(Direction::Right),
        "up" | "above" => Ok(Direction::Up),
        "down" | "below" => Ok(Direction::Down),
        other => Err(format!("未知方向「{other}」；可用 left/right/up/down")),
    }
}

struct Inner {
    queue: Mutex<VecDeque<Request>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// Cloneable handle held by the runtime tool. Each clone shares one UI queue.
#[derive(Clone)]
pub(super) struct Control(Arc<Inner>);

pub(super) struct Request {
    action: Action,
    reply: oneshot::Sender<Result<String, String>>,
}

impl Control {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Inner {
            queue: Mutex::new(VecDeque::new()),
            wake: Arc::new(wake),
        }))
    }

    /// Queues one action and awaits the UI thread's reply. The await yields on
    /// wasm, so egui keeps running and can drain the queue between frames.
    pub async fn execute(&self, action: Action) -> Result<String, String> {
        let (reply, receiver) = oneshot::channel();
        {
            let mut queue = self.0.queue.lock().unwrap_or_else(PoisonError::into_inner);
            if queue.len() >= MAX_PENDING {
                return Err("pane 操作排队过多，请缩小操作范围后重试".into());
            }
            queue.push_back(Request { action, reply });
        }
        (self.0.wake)();
        receiver
            .await
            .map_err(|_| "Ziel 窗口已关闭，pane 操作未执行".to_owned())?
    }

    pub fn drain(&self) -> VecDeque<Request> {
        std::mem::take(&mut *self.0.queue.lock().unwrap_or_else(PoisonError::into_inner))
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn has_pending(&self) -> bool {
        !self
            .0
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    /// Test seam for the loopback runtime test: answer every queued action
    /// without an egui Harness.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn answer_pending_for_test(
        &self,
        answer: impl Fn(Action) -> Result<String, String>,
    ) -> usize {
        let mut queue = self.0.queue.lock().unwrap_or_else(PoisonError::into_inner);
        let count = queue.len();
        while let Some(Request { action, reply }) = queue.pop_front() {
            let _ = reply.send(answer(action));
        }
        count
    }
}

impl Harness {
    /// Executes pane requests from every running model on the UI thread. Called
    /// before the dock draws, so an open/move is visible in the same frame.
    pub(super) fn poll_pane_control(&mut self) {
        for request in self.pane_control.drain() {
            let Request { action, reply } = request;
            if reply.is_canceled() {
                continue;
            }
            let result = self.run_pane_action(action);
            let _ = reply.send(result);
        }
    }

    fn run_pane_action(&mut self, action: Action) -> Result<String, String> {
        match action {
            Action::List => Ok(self.pane_report()),
            Action::Read { pane, max_chars } => self.read_pane(pane, max_chars),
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
    pub(super) fn close_pane_tab(&mut self, id: u64) -> Result<PaneContent, String> {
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

    /// Terminal sessions belong to the tab id; document buffers are keyed by
    /// view. Removing the last tab for a view must drop its buffer.
    pub(super) fn release_tab_state(&mut self, id: u64, content: &PaneContent) {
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

pub(super) fn view_name(content: &PaneContent) -> String {
    match content {
        PaneContent::Conversation => "conversation".into(),
        PaneContent::Diff => "diff".into(),
        PaneContent::Usage => "usage".into(),
        PaneContent::Terminal => "terminal".into(),
        PaneContent::Files => "files".into(),
        PaneContent::Markdown(_) => "markdown".into(),
        PaneContent::Editor(_) => "editor".into(),
        PaneContent::AdapterScript(_) => "adapter-script".into(),
        PaneContent::PromptEditor(_) => "prompt-editor".into(),
        PaneContent::WebGuide => "guide:web".into(),
        PaneContent::VoiceGuide => "guide:voice".into(),
        PaneContent::ImageGuide => "guide:image".into(),
        PaneContent::DocGuide => "guide:doc".into(),
    }
}

fn describe_rect(rect: Rect, area: Rect) -> String {
    let size = format!("{}×{}", rect.width().round(), rect.height().round());
    if area.width() <= 0. || area.height() <= 0. {
        return format!("{size} @ ({}, {})", rect.min.x.round(), rect.min.y.round());
    }
    let x = (rect.min.x - area.min.x) / area.width() * 100.;
    let y = (rect.min.y - area.min.y) / area.height() * 100.;
    let w = rect.width() / area.width() * 100.;
    let h = rect.height() / area.height() * 100.;
    let horizontal = if x + w / 2. < 33. {
        "左"
    } else if x + w / 2. > 67. {
        "右"
    } else {
        "中"
    };
    let vertical = if y + h / 2. < 33. {
        "上"
    } else if y + h / 2. > 67. {
        "下"
    } else {
        "中"
    };
    format!(
        "{horizontal}{vertical}，{size} @ ({}, {})，约 {w:.0}%×{h:.0}%",
        rect.min.x.round(),
        rect.min.y.round()
    )
}

fn clip(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(max_chars).collect();
    let _ = write!(clipped, "\n…（已截断，共 {total} 字符）");
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn test_app(ctx: &eframe::egui::Context) -> Harness {
        let mut app = Harness::new(ctx);
        app.pane_bounds = Rect::from_min_size(pos2(0., 0.), vec2(1200., 700.));
        app
    }

    fn open_terminal(app: &mut Harness) -> u64 {
        app.run_pane_action(Action::Open {
            view: ViewSpec::Terminal,
            target: None,
            placement: Placement::Auto,
        })
        .expect("terminal opens");
        // The returned text includes the layout, so read the id from the dock.
        app.panes.find_view(&PaneContent::Terminal).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn list_describes_the_conversation_and_its_protection() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let report = app.run_pane_action(Action::List).unwrap();
        assert!(report.contains("id=1"));
        assert!(report.contains("view=conversation"));
        assert!(report.contains("受保护"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn conversation_tab_cannot_be_closed_replaced_or_moved() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let terminal = open_terminal(&mut app);
        for action in [
            Action::Close { pane: Some(1) },
            Action::SetView {
                pane: Some(1),
                view: ViewSpec::Files,
            },
            Action::Move {
                pane: 1,
                target: terminal,
                direction: None,
            },
        ] {
            let error = app.run_pane_action(action).unwrap_err();
            assert!(error.contains("受保护"), "unexpected error: {error}");
        }
        assert_eq!(app.panes.content_of(1), Some(PaneContent::Conversation));
        assert_eq!(app.panes.tab_count(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn open_read_close_and_move_work_on_non_conversation_panes() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let terminal = open_terminal(&mut app);
        assert_eq!(app.panes.tab_count(), 2);
        assert_eq!(app.panes.layout().len(), 2, "auto opens a physical split");

        let read = app
            .run_pane_action(Action::Read {
                pane: Some(terminal),
                max_chars: 4000,
            })
            .unwrap();
        assert!(read.contains("terminal"));

        let files = app
            .run_pane_action(Action::Open {
                view: ViewSpec::Files,
                target: Some(terminal),
                placement: Placement::Tab,
            })
            .unwrap();
        assert!(files.contains("files"));
        assert_eq!(app.panes.tab_count(), 3);
        assert_eq!(app.panes.layout().len(), 2, "tab joins the terminal leaf");

        let files_id = app.panes.find_view(&PaneContent::Files).unwrap();
        app.run_pane_action(Action::Move {
            pane: files_id,
            target: 1,
            direction: Some(Direction::Right),
        })
        .expect("move to the conversation side");
        assert_eq!(app.panes.tab_count(), 3);

        app.run_pane_action(Action::Close {
            pane: Some(terminal),
        })
        .expect("non-conversation pane closes");
        assert_eq!(app.panes.tab_count(), 2);
        assert!(app.panes.find_view(&PaneContent::Terminal).is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn files_views_open_repeatedly_and_duplicate_views_may_be_replaced() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        for _ in 0..3 {
            app.run_pane_action(Action::Open {
                view: ViewSpec::Files,
                target: None,
                placement: Placement::Auto,
            })
            .expect("each files request opens another pane");
        }
        let ids = app
            .panes
            .layout()
            .into_iter()
            .flat_map(|leaf| leaf.tabs)
            .filter(|tab| tab.content == PaneContent::Files)
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 3, "no view-type count limit");
        assert_eq!(app.panes.tab_count(), 4);
        assert!(app.panes.find_view(&PaneContent::Conversation).is_some());

        // Replacing one tab with a view already shown elsewhere is allowed.
        let report = app
            .run_pane_action(Action::SetView {
                pane: Some(ids[0]),
                view: ViewSpec::Usage,
            })
            .unwrap();
        assert!(report.contains("usage"));
        app.run_pane_action(Action::SetView {
            pane: Some(ids[0]),
            view: ViewSpec::Files,
        })
        .expect("a second files tab may exist");
        let files = app
            .panes
            .layout()
            .into_iter()
            .flat_map(|leaf| leaf.tabs)
            .filter(|tab| tab.content == PaneContent::Files)
            .count();
        assert_eq!(files, 3);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn adapter_and_guide_views_are_readable_without_a_filesystem() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let script = AdapterScript::Web(app.book.web_providers[0].id);
        app.run_pane_action(Action::Open {
            view: ViewSpec::Adapter(script),
            target: None,
            placement: Placement::Tab,
        })
        .unwrap();
        let id = app
            .panes
            .find_view(&PaneContent::AdapterScript(script))
            .unwrap();
        let text = app
            .run_pane_action(Action::Read {
                pane: Some(id),
                max_chars: 20_000,
            })
            .unwrap();
        assert!(text.contains("fn request"), "adapter source is readable");

        app.run_pane_action(Action::Open {
            view: ViewSpec::Guide(Guide::Web),
            target: None,
            placement: Placement::Split(Direction::Right),
        })
        .unwrap();
        let id = app.panes.find_view(&PaneContent::WebGuide).unwrap();
        let text = app
            .run_pane_action(Action::Read {
                pane: Some(id),
                max_chars: 20_000,
            })
            .unwrap();
        assert!(text.contains("request(ctx)"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn model_can_list_prompt_editor_but_cannot_read_or_discard_its_draft() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let prompt = crate::prompts::Prompt::ALL[0];
        let content = PaneContent::PromptEditor(prompt);
        let id = app.panes.open_tab_at(content.clone(), None).unwrap();
        let private = "private draft text";
        app.prompt_docs.insert(
            prompt,
            crate::editor::EditorDoc::new(Path::new("prompt.txt"), private.into()),
        );
        let report = app.run_pane_action(Action::List).unwrap();
        assert!(report.contains("view=prompt-editor"));
        assert!(!report.contains(private));
        for action in [
            Action::Read {
                pane: None,
                max_chars: 4000,
            },
            Action::Read {
                pane: Some(id),
                max_chars: 4000,
            },
            Action::Close { pane: Some(id) },
            Action::SetView {
                pane: Some(id),
                view: ViewSpec::Files,
            },
        ] {
            let error = app.run_pane_action(action).unwrap_err();
            assert!(error.contains("私有设置编辑器"));
            assert!(!error.contains(private));
        }
        assert_eq!(app.panes.content_of(id), Some(content));
        assert_eq!(app.prompt_docs[&prompt].text, private);
        assert!(
            ToolArgs {
                action: "open".into(),
                view: Some("prompt-editor".into()),
                ..empty_args()
            }
            .into_action()
            .is_err()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tool_args_parse_natural_actions_and_reject_protected_or_escaping_views() {
        let action = ToolArgs {
            action: "open".into(),
            view: Some("terminal".into()),
            placement: Some("split".into()),
            direction: Some("down".into()),
            target: Some(1),
            ..empty_args()
        }
        .into_action()
        .unwrap();
        assert_eq!(
            action,
            Action::Open {
                view: ViewSpec::Terminal,
                target: Some(1),
                placement: Placement::Split(Direction::Down),
            }
        );

        let read = ToolArgs {
            action: "read".into(),
            max_chars: Some(99_999),
            ..empty_args()
        }
        .into_action()
        .unwrap();
        assert!(matches!(
            read,
            Action::Read {
                max_chars: MAX_READ_CHARS,
                ..
            }
        ));

        let error = ToolArgs {
            action: "open".into(),
            view: Some("conversation".into()),
            ..empty_args()
        }
        .into_action()
        .unwrap_err();
        assert!(error.contains("受保护"));

        let error = ToolArgs {
            action: "open".into(),
            view: Some("editor".into()),
            path: Some("../secret".into()),
            ..empty_args()
        }
        .into_action()
        .unwrap_err();
        assert!(error.contains("相对路径"));

        let error = ToolArgs {
            action: "move".into(),
            pane: Some(2),
            ..empty_args()
        }
        .into_action()
        .unwrap_err();
        assert!(error.contains("target"));
    }

    fn empty_args() -> ToolArgs {
        ToolArgs {
            action: String::new(),
            pane: None,
            target: None,
            view: None,
            path: None,
            guide: None,
            adapter: None,
            adapter_id: None,
            placement: None,
            direction: None,
            max_chars: None,
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    #[test]
    fn control_bus_hands_actions_to_the_ui_thread() {
        let ctx = eframe::egui::Context::default();
        let mut app = test_app(&ctx);
        let control = app.pane_control.clone();
        let worker =
            std::thread::spawn(move || futures::executor::block_on(control.execute(Action::List)));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !app.pane_control.has_pending() {
            assert!(
                std::time::Instant::now() < deadline,
                "pane request never reached the UI"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.poll_pane_control();
        let report = worker.join().expect("worker").expect("reply");
        assert!(report.contains("view=conversation"));
    }
}
