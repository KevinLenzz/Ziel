//! Navigation and platform coordination. Session history and policy live in `sessions`.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::PathBuf,
    sync::mpsc,
};

use eframe::egui;

use crate::{
    ANSWER, Art, CHAT_NAMES, Conversation, Harness, LlmConnection, Notice, Outcome, Pair, QUESTION,
    TaskStatus, VoiceInput,
    adapter_editor::AdapterScript,
    adapter_ui::{adapter_actions, docs_button},
    agent_runtime::{ReviewPresentation, ReviewRequest, RuntimeOptions, SearchRequest},
    ai_config::{self, AiConfig, Permission},
    attachment_flow::{self, NoticeKind, ReplyNotice, RunAttachments},
    attachments::{self, Attachment},
    clipboard,
    config_doc::Document,
    config_file::ConfigIo,
    config_ui::{self, State as ConfigState},
    i18n::{self, Key, Lang},
    message_queue::Queue,
    prompts::Prompt,
    provider::{self, ErrorKind, ModelDescriptor, Provider, ProviderError},
    queue_ui,
    reply_meta::{self, SourceRef},
    roomy_style,
    session_jobs::{JobEvent, JobUpdate, Jobs, SendPlan},
    session_status,
    session_store::{self, ReplyVersion, SessionStore, StoredPair},
    session_worktree,
    sessions::{
        Book, CHAT_CONTAINER, Deletion, History, MemoryRef, ModelProviderSettings, Node, NodeError,
        NodeTemplate, PAGE_SIZE, REPO_NODE_TEMPLATE_NAME, Workspace,
    },
    show_menu, sidebar_header, voice,
    widgets::{button_row_height, labeled_input, labeled_row},
    workspace_context::{self, WorkspaceContext},
    workspace_session_row,
};

pub(super) fn restore(
    storage: Result<Box<dyn SessionStore>, String>,
    config_io: ConfigIo,
) -> (Book, Box<dyn SessionStore>, Notice, bool, ConfigState) {
    fn seed(store: &mut dyn SessionStore) -> Result<Book, String> {
        let book = Book::new(&CHAT_NAMES);
        for (index, title) in CHAT_NAMES.iter().enumerate() {
            let thread = book.sessions[index].thread().id;
            if store.len(thread)? == 0 {
                let pair = if index == 3 {
                    Pair::new(QUESTION, ANSWER)
                } else {
                    Pair::new(*title, "")
                };
                store.append(thread, &pair.stored())?;
            }
        }
        book.save(store)?;
        Ok(book)
    }
    let result = storage.and_then(|mut store| match Book::load(&*store)? {
        Some(book) => Ok((book, store, "".into(), false)),
        None => {
            let book = seed(&mut *store)?;
            Ok((book, store, "".into(), true))
        }
    });
    let (mut book, mut store, mut status, demo) = match result {
        Ok(result) => result,
        Err(error) => {
            let mut store = session_store::memory();
            let book = seed(&mut *store).unwrap_or_else(|_| Book::new(&CHAT_NAMES));
            (
                book,
                store,
                Notice::Text(format!("存储不可用：本次仅保存在内存中。{error}").into()),
                true,
            )
        }
    };
    let config = bootstrap_config(&mut book, &mut *store, config_io);
    if config.error.is_some() && matches!(&status, Notice::Text(text) if text.is_empty()) {
        status = Notice::Error(config.error.clone().unwrap_or_default().into());
    }
    (book, store, status, demo, config)
}

/// Applies the TOML document before the first UI frame, or creates it from the
/// loaded book. A parse/validation error keeps the JSON-backed settings and
/// exposes the rejected text in the editor for repair.
fn bootstrap_config(book: &mut Book, store: &mut dyn SessionStore, io: ConfigIo) -> ConfigState {
    let language = book.language;
    let fallback = Document::from_book(book).to_toml().unwrap_or_default();
    match io.read() {
        Ok(Some(text)) => match Document::parse(&text).and_then(|document| document.apply(book)) {
            Ok(()) => {
                if let Err(error) = book.save(store) {
                    let mut state = ConfigState::new(io, fallback);
                    state.error = Some(error);
                    return state;
                }
                let mut state = ConfigState::new(io, text);
                state.notice = Some(i18n::t(language, Key::ConfigLoaded).into());
                state
            }
            Err(error) => {
                let mut state = ConfigState::new(io, fallback);
                state.editor = text.clone();
                state.observed = text;
                state.error = Some(error);
                state
            }
        },
        Ok(None) => {
            let mut state = ConfigState::new(io, fallback.clone());
            match state.io.write(&fallback) {
                Ok(()) => match state.io.warning() {
                    Some(reason) => {
                        state.error = Some(reason.to_owned());
                    }
                    None => {
                        state.notice = Some(i18n::t(language, Key::ConfigGenerated).into());
                    }
                },
                Err(error) => state.error = Some(error),
            }
            state
        }
        Err(error) => {
            let mut state = ConfigState::new(io, fallback);
            state.error = Some(error);
            state
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Tab {
    #[default]
    Memory,
    Models,
    Code,
    Editor,
    Web,
    Voice,
    Images,
    Docs,
    Desktop,
    FileTree,
    Archive,
    Shortcuts,
    Prompts,
    Orchestration,
    Config,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArchiveDeleteTarget {
    Workspace(usize),
    Node { workspace: usize, node: u64 },
    Session(usize),
}

pub(super) enum Dialog {
    NewSession {
        workspace: usize,
        /// Owning node inside `workspace`; `None` creates a direct workspace
        /// or Chat session without Git features.
        node: Option<u64>,
        title: String,
    },
    NewNode(NodeDraft),
    NewWorkspace {
        title: String,
        path: String,
        error: Option<String>,
    },
    Merge {
        session: usize,
    },
    DeleteArchived {
        target: ArchiveDeleteTarget,
    },
    Manage,
    PickView {
        direction: crate::panes::Direction,
    },
}

#[derive(Clone)]
enum DialogAction {
    Confirm,
    CreateWithWorktree,
    Cancel,
    Pick(crate::panes::PaneContent),
}

/// Draft for the New Node dialog. The template editor is kept in the same draft
/// so adding or deleting a preset never closes the modal or loses typed fields.
pub(super) struct NodeDraft {
    pub workspace: usize,
    pub title: String,
    pub folder: String,
    pub prompt: String,
    pub repo: bool,
    pub error: Option<String>,
    pub template_name: String,
    pub template_prompt: String,
    pub template_error: Option<String>,
}

impl NodeDraft {
    fn new(workspace: usize) -> Self {
        Self {
            workspace,
            title: String::new(),
            folder: String::new(),
            prompt: String::new(),
            repo: false,
            error: None,
            template_name: String::new(),
            template_prompt: String::new(),
            template_error: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Pending {
    pub(super) question: String,
    /// Absolute reply index on the job's thread, independent of paging and focus.
    regenerates: Option<usize>,
    /// Names copied from the draft at send time so the pending bubble shows the
    /// same attachment line that will be written to the transcript.
    pub(super) attachments: Vec<String>,
    /// Full contents kept for the duration of the request so a provider failure
    /// or a stop can put the files back into the composer without re-reading.
    pub(super) files: Vec<Attachment>,
    /// Web results reported by the search tool just before the terminal event.
    pub(super) sources: Vec<SourceRef>,
    /// Fallback/parsing notices collected while the reply streams. Persisted
    /// next to the finished answer.
    pub(super) notices: Vec<ReplyNotice>,
    pub(super) progress: String,
    reasoning: Option<crate::reasoning::Update>,
}

impl Pending {
    pub(super) fn view(&self) -> crate::conversation::PendingView<'_> {
        crate::conversation::PendingView {
            regenerates: self.regenerates,
            question: &self.question,
            attachments: &self.attachments,
            progress: &self.progress,
            notices: &self.notices,
            reasoning: self.reasoning.as_ref(),
        }
    }
    /// Persisted shape for a finished reply. Notices are user-visible history
    /// and are stored next to the answer; attachments keep only their names.
    fn stored(&self, answer: String) -> StoredPair {
        StoredPair {
            question: self.question.clone(),
            answer,
            reasoning: self.reasoning.as_ref().map(|update| update.output.clone()),
            bookmarked: false,
            hidden: false,
            attachments: self.attachments.clone(),
            created_at: Some(reply_meta::now_unix()),
            sources: self.sources.clone(),
            notices: self.notices.clone(),
            alternatives: Vec::new(),
        }
    }

    fn reply_version(&mut self, answer: String) -> ReplyVersion {
        ReplyVersion {
            answer,
            reasoning: self.reasoning.take().map(|update| update.output),
            created_at: Some(reply_meta::now_unix()),
            sources: mem::take(&mut self.sources),
            notices: mem::take(&mut self.notices),
        }
    }
}

type Discovery = Result<Vec<ModelDescriptor>, ProviderError>;

#[cfg(not(target_arch = "wasm32"))]
enum GitResult {
    Created {
        workspace: usize,
        node: Option<u64>,
        title: String,
        id: u64,
        tree: session_worktree::Worktree,
    },
    Merged,
}

pub(super) type WebTestOutcome = Result<Vec<crate::websearch::WebResult>, String>;
pub(super) type WebTestReceiver = mpsc::Receiver<WebTestOutcome>;
pub(super) type VoiceTestOutcome = Result<String, voice::TranscriptionError>;
pub(super) type VoiceTestReceiver = mpsc::Receiver<VoiceTestOutcome>;

pub(super) struct SessionControls {
    pub show_more: bool,
    tab: Tab,
    pub(super) dialog: Option<Dialog>,

    pub(super) jobs: Jobs,
    pub(super) pending: HashMap<u64, Pending>,
    /// Unsent outboxes, scoped to branches and never written to SessionStore.
    pub(super) queues: HashMap<u64, Queue>,
    /// Editable TOML configuration mirror. Its editor buffer is independent of
    /// the last applied document so external hot reload cannot discard drafts.
    pub(super) config: ConfigState,
    drafts: HashMap<u64, String>,
    parked: HashMap<u64, Conversation>,
    catalog: Vec<ModelDescriptor>,

    discoveries: HashMap<String, mpsc::Receiver<Discovery>>,
    collapsed_workspaces: HashSet<usize>,
    /// Node rows are expanded by default; only explicitly collapsed ids are stored.
    collapsed_nodes: HashSet<u64>,
    branch_name: String,
    delegation: String,
    peer: Option<usize>,
    peer_message: String,
    memory_pages: HashMap<usize, usize>,
    code_theme_dirty: bool,
    pub(super) workspace_context: HashMap<PathBuf, WorkspaceContext>,
    /// Full directory tree for the Files view, scanned once per workspace
    /// root. Kept separate from `workspace_context`, which is a bounded AI
    /// prompt preview and must not drive the visible tree.
    pub(super) file_trees: HashMap<PathBuf, Result<crate::file_tree::FileNode, String>>,
    /// Openness of every folder in the Files view, keyed by `(root thread id,
    /// pane tab id)`. Each Files tab (in any view, in any pane) has its own
    /// state; keeping it here instead of egui's persisted widget state lets the
    /// 「全部展开」/「全部折叠」 buttons and the default-expansion setting drive it.
    pub(super) file_tree_states: HashMap<(u64, u64), egui_ltreeview::TreeViewState<String>>,
    /// One in-flight web-provider test call. Polled by the settings page; the
    /// provider id keys the result shown under its row.
    pub(super) web_test: Option<(u64, WebTestReceiver)>,
    /// Last finished test outcome, shown under the matching provider row.
    pub(super) web_test_result: Option<(u64, WebTestOutcome)>,
    /// Target page for fetch-provider tests. The provider endpoint is the API
    /// address (for example `api.tavily.com/extract`), never the page to
    /// extract, so tests need a separate URL. Only a probe: live calls still
    /// receive their real target through `ctx.url`.
    pub(super) web_test_url: String,
    /// One in-flight speech-provider test. The sample is a short silent WAV, so
    /// it verifies transport/auth without opening the microphone.
    pub(super) voice_test: Option<(u64, VoiceTestReceiver)>,
    pub(super) voice_test_result: Option<(u64, VoiceTestOutcome)>,
    /// Files waiting for the next send, keyed by thread so switching sessions
    /// preserves each composer's attachments. Contents stay in memory only.
    pub(super) attachments: HashMap<u64, Vec<Attachment>>,
    /// One in-flight platform picker. The id is the thread active when the
    /// picker opened, not whichever session is selected when it finishes.
    pub(super) attach_pick: Option<(u64, mpsc::Receiver<attachments::PickOutcome>)>,
    #[cfg(not(target_arch = "wasm32"))]
    folder_pick: Option<mpsc::Receiver<Option<PathBuf>>>,
    #[cfg(not(target_arch = "wasm32"))]
    git: Option<mpsc::Receiver<Result<GitResult, String>>>,
}

impl Default for SessionControls {
    fn default() -> Self {
        Self {
            show_more: false,
            tab: Tab::default(),
            dialog: None,

            jobs: Jobs::default(),
            pending: HashMap::new(),
            queues: HashMap::new(),
            config: ConfigState::new(ConfigIo::memory(), String::new()),
            drafts: HashMap::new(),
            parked: HashMap::new(),
            catalog: Vec::new(),
            discoveries: HashMap::new(),
            collapsed_workspaces: HashSet::new(),
            collapsed_nodes: HashSet::new(),
            branch_name: String::new(),
            delegation: String::new(),
            peer: None,
            peer_message: String::new(),
            memory_pages: HashMap::new(),
            code_theme_dirty: false,
            workspace_context: HashMap::new(),
            file_trees: HashMap::new(),
            file_tree_states: HashMap::new(),
            web_test: None,
            web_test_result: None,
            web_test_url: "https://example.com/".into(),
            voice_test: None,
            voice_test_result: None,
            attachments: HashMap::new(),
            attach_pick: None,
            #[cfg(not(target_arch = "wasm32"))]
            folder_pick: None,
            #[cfg(not(target_arch = "wasm32"))]
            git: None,
        }
    }
}

/// A small live preview of one theme: paper/sidebar/ink from its real palette.
/// Drawn by the picker in 「更多」; selecting is handled by the caller so the
/// switch path stays shared with future commands.
fn theme_card(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    kind: crate::theme::ThemeKind,
    selected: bool,
) -> egui::Response {
    let scale = art.scale;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(145., 96.) * scale, egui::Sense::click());
    let palette = kind.palette();
    let corner = egui::CornerRadius::same((6. * scale) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, corner, palette.paper);
    painter.rect_stroke(
        rect,
        corner,
        egui::Stroke::new(1.5 * scale, palette.divider),
        egui::StrokeKind::Inside,
    );
    let strip = egui::Rect::from_min_size(rect.min, egui::vec2(38. * scale, rect.height()));
    painter.rect_filled(strip, corner, palette.sidebar);
    painter.circle_filled(
        egui::pos2(strip.center().x, rect.top() + 20. * scale),
        6. * scale,
        palette.ink,
    );
    for (index, width) in [74., 58., 66.].into_iter().enumerate() {
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(
                    rect.left() + 50. * scale,
                    rect.top() + (16. + index as f32 * 12.) * scale,
                ),
                egui::vec2(width * scale, 5. * scale),
            ),
            egui::CornerRadius::same(2),
            palette.ink.gamma_multiply(0.78),
        );
    }
    painter.text(
        egui::pos2(rect.left() + 50. * scale, rect.bottom() - 18. * scale),
        egui::Align2::LEFT_CENTER,
        kind.short_label(),
        egui::FontId::proportional(11. * art.font_scale),
        palette.ink,
    );
    if selected {
        painter.rect_stroke(
            rect,
            corner,
            egui::Stroke::new(2. * scale, art.colors.ink),
            egui::StrokeKind::Inside,
        );
    } else if response.hovered() {
        painter.rect_stroke(
            rect,
            corner,
            egui::Stroke::new(1.5 * scale, art.colors.ink),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, kind.full_label())
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(kind.full_label())
}

impl SessionControls {
    /// Restore known model IDs without making any requests on launch/reload.
    pub(super) fn for_book(book: &Book) -> Self {
        Self {
            catalog: book.configured_models(),
            ..Self::default()
        }
    }

    /// Switches “More” straight to the shortcut editor, used by F1 and the Help action.
    pub(super) fn open_shortcuts(&mut self) {
        self.show_more = true;
        self.tab = Tab::Shortcuts;
    }
}

/// Maps a domain-level node error to the localized message shown in the dialog.
fn node_error_message(lang: Lang, error: NodeError) -> String {
    let key = match error {
        NodeError::MissingName => Key::NodeErrorMissingName,
        NodeError::MissingFolder => Key::NodeErrorMissingFolder,
        NodeError::MissingPrompt => Key::NodeErrorMissingPrompt,
        NodeError::FolderAbsolute => Key::NodeErrorFolderAbsolute,
        NodeError::FolderEscapes => Key::NodeErrorFolderEscapes,
        NodeError::FolderBackslash => Key::NodeErrorFolderBackslash,
        NodeError::Duplicate => Key::NodeErrorDuplicate,
        NodeError::UnknownWorkspace | NodeError::IdExhausted => Key::NodeErrorUnavailable,
    };
    i18n::t(lang, key).to_owned()
}

/// Appends dictated text without gluing words together. Chinese does not need a
/// space, but inserting one after existing Latin text keeps dictation usable.
fn push_transcript(draft: &mut String, text: &str) {
    if !draft.is_empty() && !draft.chars().last().is_some_and(char::is_whitespace) {
        draft.push(' ');
    }
    draft.push_str(text);
}

/// Destructive archive-row action. Red text separates it from Restore while
/// keeping the same paper/ink button shape as the rest of the settings page.
fn delete_button(ui: &mut egui::Ui, lang: Lang) -> bool {
    ui.add(egui::Button::new(
        egui::RichText::new(i18n::t(lang, Key::ArchiveDelete)).color(ui.visuals().error_fg_color),
    ))
    .clicked()
}

impl Harness {
    pub(super) fn persist_sessions(&mut self) {
        self.persist_state_only();
        if let Err(error) = self.controls.config.sync_from_book(&self.book) {
            self.controls.config.error = Some(error);
        }
    }

    /// Persists the session/structure metadata without rewriting the TOML
    /// mirror. Used when the TOML itself was just applied or hot-reloaded, so
    /// user formatting/comments in the file are preserved.
    pub(super) fn persist_state_only(&mut self) {
        if let Err(error) = self.book.save(&mut *self.store) {
            let label = i18n::t(self.book.language, Key::SettingsNotSaved);
            self.status = Notice::Error(format!("{label}: {error}").into());
        }
    }

    fn active_thread(&self) -> u64 {
        self.book.sessions[self.selected].thread().id
    }

    pub(super) fn select_session(&mut self, index: usize) {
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

    fn park_draft(&mut self) {
        if !self.draft.is_empty() {
            self.controls
                .drafts
                .insert(self.active_thread(), mem::take(&mut self.draft));
        }
    }

    fn restore_draft(&mut self) {
        self.draft = self
            .controls
            .drafts
            .remove(&self.active_thread())
            .unwrap_or_default();
    }

    fn switch_view(&mut self, old: u64) {
        let new = self.active_thread();
        let view = self.controls.parked.remove(&new).unwrap_or_default();
        self.controls.parked.insert(
            old,
            mem::replace(&mut self.conversations[self.selected], view),
        );
        self.restore_draft();
        self.conversations[self.selected].task_status.review();
    }

    pub(super) fn ensure_history(&mut self) {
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

    pub(super) fn load_earlier(&mut self, index: usize) {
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

    pub(super) fn save_pair(&mut self, index: usize, visible: usize) {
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

    pub(super) fn remember_pair(&mut self, index: usize, visible: usize) {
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

    fn workspace_rows(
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

    pub(super) fn named_workspace_sections(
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

    pub(super) fn open_new_session(&mut self, workspace: usize) {
        self.controls.dialog = Some(Dialog::NewSession {
            workspace,
            node: None,
            title: String::new(),
        });
    }

    pub(super) fn open_new_session_in_node(&mut self, workspace: usize, node: u64) {
        if self.book.node(workspace, Some(node)).is_none() {
            return;
        }
        self.controls.dialog = Some(Dialog::NewSession {
            workspace,
            node: Some(node),
            title: String::new(),
        });
    }

    pub(super) fn open_new_node(&mut self, workspace: usize) {
        if workspace == CHAT_CONTAINER || workspace >= self.book.workspaces.len() {
            return;
        }
        self.controls.dialog = Some(Dialog::NewNode(NodeDraft::new(workspace)));
    }

    pub(super) fn open_pick_view(&mut self, direction: crate::panes::Direction) {
        self.controls.dialog = Some(Dialog::PickView { direction });
    }

    pub(super) fn open_new_workspace(&mut self) {
        self.controls.dialog = Some(Dialog::NewWorkspace {
            title: String::new(),
            path: String::new(),
            error: None,
        });
    }

    pub(super) fn config_menu(&mut self, button: &egui::Response, scale: f32) {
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

    pub(super) fn send_tip(&self) -> &'static str {
        if self.should_enqueue(self.active_thread()) {
            i18n::t(self.book.language, Key::QueueInsteadOfSend)
        } else if self.book.sessions[self.selected].config.is_local_demo() {
            "发送（本地演示）"
        } else {
            "发送给所选模型端点"
        }
    }

    fn should_enqueue(&self, thread: u64) -> bool {
        self.controls.jobs.is_active(thread)
            || self
                .controls
                .queues
                .get(&thread)
                .is_some_and(|queue| !queue.is_empty())
    }

    pub(super) fn send_draft(&mut self, ctx: &egui::Context) {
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

    pub(super) fn queue_height(&self, art: &Art<'_>, height: f32) -> f32 {
        self.controls
            .queues
            .get(&self.active_thread())
            .filter(|queue| !queue.is_empty())
            .map_or(0., |queue| {
                queue_ui::preferred_height(queue, art).min(height * 0.32)
            })
    }

    pub(super) fn show_message_queue(&mut self, ui: &mut egui::Ui, art: &Art<'_>, height: f32) {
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

    pub(super) fn apply_queue_action(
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

    fn sync_steer(&mut self, thread: u64) {
        let row = self
            .controls
            .queues
            .get(&thread)
            .filter(|queue| !queue.paused)
            .and_then(|queue| queue.steer);
        self.controls.jobs.steer(thread, row);
    }

    pub(super) fn pause_message_queue(&mut self, thread: u64) {
        if let Some(queue) = self.controls.queues.get_mut(&thread) {
            queue.pause();
        }
        self.sync_steer(thread);
    }

    /// Submit only after the preceding turn is stored. A synchronous failure
    /// restores the exact row, so changing settings can make a retry possible.
    fn dispatch_queued(&mut self, thread: u64, id: u64, ctx: &egui::Context) {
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
    fn save_interrupted(&mut self, thread: u64) -> bool {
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
    pub(super) fn draft_attachment_count(&self) -> usize {
        let thread = self.book.sessions[self.selected].thread().id;
        self.controls.attachments.get(&thread).map_or(0, Vec::len)
    }

    /// Builds the per-send search tool configuration. Kept separate from
    /// [`Self::submit`] so the toggle, demo-mode and provider-selection rules
    /// are testable without a network or a live job queue. The query comes from
    /// the model at tool-call time, not from the harness or the user message.
    fn conversation_search(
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

    pub(super) fn regenerate(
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

    pub(super) fn stop_pending(&mut self, index: usize, thread: u64, ctx: &egui::Context) {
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

    fn submit(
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
    fn review_request(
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

    pub(super) fn restore_failed_prompt(&mut self, thread: u64, question: String) {
        if self.active_thread() == thread && self.draft.is_empty() {
            self.draft = question;
        } else if self.active_thread() != thread {
            self.controls.drafts.entry(thread).or_insert(question);
        }
    }

    /// Puts files from a stopped or failed request back into the composer.
    /// Appends instead of replacing: the user may have attached new files while
    /// the request was running, and those must survive the failure too.
    pub(super) fn restore_attachment_files(&mut self, thread: u64, files: Vec<Attachment>) {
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

    pub(super) fn poll_sessions(&mut self, ctx: &egui::Context) {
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

    fn apply_job_events(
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
    pub(super) fn poll_voice(&mut self, ctx: &egui::Context) {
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
    fn append_transcript(&mut self, thread: u64, text: &str) {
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
    pub(super) fn toggle_voice(&mut self, ctx: &egui::Context) {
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

    fn poll_discovery(&mut self) {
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

    pub(super) fn more_screen(&mut self, ui: &mut egui::Ui, art: &Art<'_>, bounds: egui::Rect) {
        let body = egui::Rect::from_min_max(
            bounds.min + egui::vec2(14. * art.scale, 0.),
            bounds.max - egui::vec2(14. * art.scale, 8. * art.scale),
        );
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("more-view").max_rect(body),
            |ui| {
                ui.set_clip_rect(body);
                roomy_style(ui.style_mut(), art.scale);
                let lang = self.book.language;
                ui.add_space(48. * art.scale);
                ui.horizontal(|ui| {
                    if art
                        .flow_button(
                            ui,
                            "more-back",
                            "arrow-left",
                            24.,
                            i18n::t(lang, Key::BackToChat),
                        )
                        .clicked()
                    {
                        self.controls.show_more = false;
                        ui.ctx().request_repaint();
                    }
                    ui.heading(i18n::t(lang, Key::More));
                });
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::Language));
                    ui.selectable_value(&mut self.book.language, Lang::Zh, "中文");
                    ui.selectable_value(&mut self.book.language, Lang::En, "English");
                });
                if self.book.language != lang {
                    self.persist_sessions();
                }
                ui.horizontal_top(|ui| {
                    ui.label(i18n::t(lang, Key::Theme));
                    ui.add_space(8. * art.scale);
                    // Keep the picker one row high and scroll sideways. Six full
                    // cards would otherwise wrap differently at every window size
                    // and push the settings categories below the viewport. Cap the
                    // viewport to the body so cards cannot paint past the content
                    // margin, and leave trailing padding when scrolled to the end.
                    let width = (ui.available_width() - 8. * art.scale).max(0.);
                    let scrolled = egui::ScrollArea::horizontal()
                        .id_salt("theme-cards")
                        .max_width(width)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for kind in crate::theme::ThemeKind::all() {
                                    let selected = self.book.theme == kind;
                                    let card = theme_card(ui, art, kind, selected);
                                    if card.clicked() && !selected {
                                        self.apply_theme(ui.ctx(), art, kind);
                                    }
                                }
                                ui.add_space(8. * art.scale);
                            });
                        });
                    if scrolled.content_size.x > scrolled.inner_rect.width() + 1. {
                        // The themed scrollbars are intentionally invisible, so a
                        // hard cut would look like a layout bug. Fade the right edge
                        // to show that the carousel continues.
                        let fade = egui::Rect::from_min_max(
                            egui::pos2(
                                scrolled.inner_rect.right() - 18. * art.scale,
                                scrolled.inner_rect.top(),
                            ),
                            scrolled.inner_rect.right_bottom(),
                        );
                        let mut mesh = egui::Mesh::default();
                        mesh.colored_vertex(fade.left_top(), egui::Color32::TRANSPARENT);
                        mesh.colored_vertex(fade.right_top(), art.colors.paper);
                        mesh.colored_vertex(fade.right_bottom(), art.colors.paper);
                        mesh.colored_vertex(fade.left_bottom(), egui::Color32::TRANSPARENT);
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        ui.painter().add(egui::Shape::mesh(mesh));
                    }
                });
                let title = ui.label(i18n::t(lang, Key::ThemeToggleTitle));
                title.on_hover_text(i18n::t(lang, Key::ThemeToggleHint));
                let light_before = self.book.light_theme;
                let dark_before = self.book.dark_theme;
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::ThemeLight));
                    for kind in crate::theme::ThemeKind::light_options() {
                        ui.selectable_value(&mut self.book.light_theme, kind, kind.short_label());
                    }
                });
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::ThemeDark));
                    for kind in crate::theme::ThemeKind::dark_options() {
                        ui.selectable_value(&mut self.book.dark_theme, kind, kind.short_label());
                    }
                });
                let light_changed = self.book.light_theme != light_before;
                let dark_changed = self.book.dark_theme != dark_before;
                if light_changed || dark_changed {
                    // If the preference being edited is the mode currently on
                    // screen, show it immediately; otherwise only persist it for
                    // the next sidebar toggle.
                    if self.effective_dark() && dark_changed {
                        self.apply_theme(ui.ctx(), art, self.book.dark_theme);
                    } else if !self.effective_dark() && light_changed {
                        self.apply_theme(ui.ctx(), art, self.book.light_theme);
                    } else {
                        self.persist_sessions();
                    }
                }
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::FontSize));
                    for (key, size) in [
                        (Key::FontSizeSmall, crate::theme::MIN_UI_FONT_SIZE),
                        (Key::FontSizeStandard, crate::theme::DEFAULT_UI_FONT_SIZE),
                        (Key::FontSizeLarge, 18.),
                        (Key::FontSizeExtraLarge, crate::theme::MAX_UI_FONT_SIZE),
                    ] {
                        if ui
                            .selectable_label(
                                (self.book.font_size - size).abs() < 0.25,
                                i18n::t(lang, key),
                            )
                            .clicked()
                        {
                            self.book.font_size = size;
                            crate::theme::apply_ui_font_size(ui.ctx(), size);
                            // Re-promote the visible session so its formulas warm
                            // at the new body size instead of waiting for the next idle pass.
                            self.warmed_thread = None;
                            self.persist_sessions();
                            ui.ctx().request_repaint();
                        }
                    }
                });
                ui.separator();
                // Settings-window layout: a category rail on the left, the
                // selected page on the right. Keeps every tab reachable without
                // a horizontally growing strip as categories are added.
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(132. * art.scale);
                        ui.set_max_width(132. * art.scale);
                        // The categories do not fit in a short window; keep
                        // the rail independently scrollable so every tab stays
                        // reachable without scrolling the page content.
                        egui::ScrollArea::vertical()
                            .id_salt("more-nav-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (tab, title) in [
                                    (Tab::Memory, i18n::t(lang, Key::TabMemory)),
                                    (Tab::Models, i18n::t(lang, Key::TabModels)),
                                    (Tab::Code, i18n::t(lang, Key::TabCode)),
                                    (Tab::Editor, i18n::t(lang, Key::TabEditor)),
                                    (Tab::Web, i18n::t(lang, Key::TabWeb)),
                                    (Tab::Voice, i18n::t(lang, Key::TabVoice)),
                                    (Tab::Images, i18n::t(lang, Key::TabImages)),
                                    (Tab::Docs, i18n::t(lang, Key::TabDocs)),
                                    (Tab::Desktop, i18n::t(lang, Key::TabDesktop)),
                                    (Tab::FileTree, i18n::t(lang, Key::TabFileTree)),
                                    (Tab::Archive, i18n::t(lang, Key::TabArchive)),
                                    (Tab::Shortcuts, i18n::t(lang, Key::TabShortcuts)),
                                    (Tab::Prompts, i18n::t(lang, Key::TabPrompts)),
                                    (Tab::Orchestration, i18n::t(lang, Key::TabOrchestration)),
                                    (Tab::Config, i18n::t(lang, Key::TabConfig)),
                                ] {
                                    ui.selectable_value(&mut self.controls.tab, tab, title);
                                }
                            });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("more-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                crate::widgets::settings_page(ui, art.scale, |ui| {
                                    match self.controls.tab {
                                        Tab::Memory => self.memory_tab(ui),
                                        Tab::Models => self.models_tab(ui, art.scale),
                                        Tab::Code => self.code_tab(ui, art),
                                        Tab::Editor => self.editor_tab(ui),
                                        Tab::Web => self.web_tab(ui),
                                        Tab::Voice => self.voice_tab(ui),
                                        Tab::Images => self.images_tab(ui, art.scale),
                                        Tab::Docs => self.docs_tab(ui, art.scale),
                                        Tab::Desktop => self.desktop_tab(ui, art.scale),
                                        Tab::FileTree => self.files_tab(ui),
                                        Tab::Archive => self.archive_tab(ui),
                                        Tab::Shortcuts => self.shortcuts_tab(ui, art.scale),
                                        Tab::Prompts => self.show_prompt_settings(ui, art),
                                        Tab::Orchestration => self.orchestration_tab(ui),
                                        Tab::Config => self.config_tab(ui, art.scale),
                                    }
                                })
                            });
                    });
                });
            },
        );
    }

    /// Default expansion of newly opened Files trees. Explicit per-folder
    /// toggles live in `SessionControls::file_tree_states`; changing the default
    /// clears them so the new choice is visible immediately.
    fn files_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::FileTreeDefaultTitle));
        ui.label(i18n::t(lang, Key::FileTreeDefaultHint));
        let current = self.book.file_tree_default;
        let mut next = current;
        for (mode, key) in [
            (
                crate::file_tree::FileTreeDefault::Expanded,
                Key::FileTreeDefaultExpanded,
            ),
            (
                crate::file_tree::FileTreeDefault::Collapsed,
                Key::FileTreeDefaultCollapsed,
            ),
        ] {
            ui.selectable_value(&mut next, mode, i18n::t(lang, key));
        }
        if next != current {
            self.book.file_tree_default = next;
            self.controls.file_tree_states.clear();
            self.persist_sessions();
        }
    }

    /// Opt-in native `agent-desktop` CLI bridge. Off by default; the browser
    /// build shows a clear unavailable notice instead of pretending it can run
    /// local processes.
    fn desktop_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DesktopTitle));
        ui.label(i18n::t(lang, Key::DesktopHint));
        ui.add_space(6.);
        ui.label(
            egui::RichText::new(i18n::t(lang, Key::DesktopWarning))
                .color(ui.visuals().warn_fg_color),
        );
        ui.add_space(8.);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = scale;
            ui.weak(i18n::t(lang, Key::DesktopUnavailable));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut changed = false;
            let mut enabled = self.book.desktop.enabled;
            if ui
                .checkbox(&mut enabled, i18n::t(lang, Key::DesktopEnable))
                .changed()
            {
                self.book.desktop.enabled = enabled;
                changed = true;
            }
            let mut executable = self.book.desktop.executable.clone();
            crate::widgets::labeled_input(
                ui,
                i18n::t(lang, Key::DesktopExecutable),
                |ui, label_id| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut executable)
                            .desired_width(f32::INFINITY)
                            .hint_text(i18n::t(lang, Key::DesktopExecutableHint)),
                    );
                    let response = response.labelled_by(label_id);
                    crate::clipboard::edit_menu(&response, scale);
                },
            );
            if executable != self.book.desktop.executable {
                self.book.desktop.executable = executable;
                changed = true;
            }
            if changed {
                self.persist_sessions();
            }
            ui.add_space(6.);
            match crate::desktop::resolve(&self.book.desktop.executable) {
                Some(path) => {
                    ui.label(i18n::t(lang, Key::DesktopFound));
                    ui.weak(path.display().to_string());
                }
                None => {
                    ui.weak(i18n::t(lang, Key::DesktopNotFound));
                }
            }
        }
    }

    /// Applies a theme everywhere: app visuals, cached textures, formula and
    /// Mermaid colors. Kept in one place so the picker cards, the sidebar toggle
    /// and theme-preference rows share exactly the same behavior.
    fn apply_theme(&mut self, ctx: &egui::Context, art: &Art<'_>, kind: crate::theme::ThemeKind) {
        self.book.theme = kind;
        self.apply_theme_kind(ctx, kind, art.scale);
        self.persist_sessions();
        ctx.request_repaint();
    }

    /// Installs the palette without touching the file or the book. The config
    /// document already carries the new theme when this runs from a TOML apply.
    fn apply_theme_kind(&mut self, ctx: &egui::Context, kind: crate::theme::ThemeKind, scale: f32) {
        self.theme_kind = kind;
        self.textures.clear();
        let palette = kind.palette();
        self.math.retheme(palette.ink, ctx.pixels_per_point());
        self.mermaid.retheme(ctx, palette, scale);
        let visuals = crate::theme::app_visuals_for(kind);
        ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
        ctx.set_visuals_of(egui::Theme::Dark, visuals);
        ctx.set_theme(if kind.dark() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
    }

    /// The sidebar light/dark button uses the two themes configured in More,
    /// instead of always forcing the built-in default palette.
    pub(super) fn toggle_light_dark(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        let target = if self.theme_kind.dark() {
            self.book.light_theme
        } else {
            self.book.dark_theme
        };
        self.apply_theme(ctx, art, target);
    }

    /// Image-recognition providers. The primary chat model is tried first; this
    /// list only runs when it cannot accept images.
    fn images_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::ImageProvidersTitle));
        ui.label(i18n::t(lang, Key::ImageProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
        }
        let mut active = self.book.active_image_provider;
        let effective = active.or_else(|| self.book.image_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.image_providers {
            ui.push_id(("image-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let actions = adapter_actions(ui, lang, AdapterScript::Image(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .image_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .image_providers
                .push(crate::vision::ImageProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            self.book
                .image_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Image(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::ImageGuide);
        }
        if changed {
            self.book.active_image_provider = active;
            self.persist_sessions();
        }
    }

    /// Custom document parsers. Provider-native file parsing and local
    /// extraction are tried first; this provider list is the last-resort parser.
    fn docs_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DocProvidersTitle));
        ui.label(i18n::t(lang, Key::DocProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
            ui.weak(i18n::t(lang, Key::JsWasmAvailable));
        } else {
            ui.weak(i18n::t(lang, Key::JsWasmOnly));
        }
        let mut active = self.book.active_doc_provider;
        let effective = active.or_else(|| self.book.doc_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.doc_providers {
            ui.push_id(("doc-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let extensions = ui.add(
                            egui::TextEdit::singleline(&mut provider.extensions)
                                .desired_width(180.)
                                .hint_text(i18n::t(lang, Key::DocExtensions)),
                        );
                        let extensions =
                            extensions.accessible_name(i18n::t(lang, Key::DocExtensions));
                        changed |= extensions.changed();
                        let actions =
                            adapter_actions(ui, lang, AdapterScript::Document(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .doc_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .doc_providers
                .push(crate::documents::DocProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            self.book.doc_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Document(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::DocGuide);
        }
        if changed {
            self.book.active_doc_provider = active;
            self.persist_sessions();
        }
    }

    fn web_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        // Finish a previous test before borrowing the provider list for editing.
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.web_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.web_test_result = Some((id, outcome));
            self.controls.web_test = None;
        }
        ui.heading(i18n::t(lang, Key::WebProvidersTitle));
        ui.label(i18n::t(lang, Key::WebProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::WebAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        let test_running = self.controls.web_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.web_test_result.clone();
        for (kind, title) in [
            (crate::websearch::WebKind::Search, Key::WebSearchTitle),
            (crate::websearch::WebKind::Fetch, Key::WebFetchTitle),
        ] {
            ui.heading(i18n::t(lang, title));
            if kind == crate::websearch::WebKind::Fetch {
                labeled_input(ui, i18n::t(lang, Key::WebTestUrl), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.controls.web_test_url)
                            .desired_width(360.),
                    );
                    field.labelled_by(label_id);
                });
                ui.weak(i18n::t(lang, Key::WebTestUrlHint));
            }
            for provider in self
                .book
                .web_providers
                .iter_mut()
                .filter(|provider| provider.kind == kind)
            {
                crate::widgets::settings_card(ui, |ui| {
                    labeled_row(ui, button_row_height(ui), |ui| {
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name).desired_width(180.),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        if ui.button(i18n::t(lang, Key::WebTest)).clicked() {
                            test_request = Some(provider.clone());
                        }
                        let actions = adapter_actions(ui, lang, AdapterScript::Web(provider.id));
                        open_script = open_script.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    if test_running == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::WebTestRunning));
                    }
                    if let Some((result_id, outcome)) = &test_result
                        && *result_id == provider.id
                    {
                        match outcome {
                            Ok(results) if results.is_empty() => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    i18n::t(lang, Key::WebTestEmpty),
                                );
                            }
                            Ok(results) => {
                                ui.weak(format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::WebTestDone),
                                    results.len()
                                ));
                            }
                            Err(error) => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("{}: {error}", i18n::t(lang, Key::WebTestFailed)),
                                );
                            }
                        }
                    }
                });
            }
            if ui.button(i18n::t(lang, Key::WebAddProvider)).clicked() {
                let id = self
                    .book
                    .web_providers
                    .iter()
                    .map(|provider| provider.id)
                    .max()
                    .unwrap_or(0)
                    + 1;
                self.book
                    .web_providers
                    .push(crate::websearch::WebProvider::new(id, kind));
                changed = true;
            }
            ui.separator();
        }
        if let Some(provider) = test_request {
            let query = "Ziel harness".to_owned();
            // Fetch tests extract this page; the provider's endpoint field is
            // the API address and must not be posted as the target URL.
            let target = (provider.kind == crate::websearch::WebKind::Fetch)
                .then(|| self.controls.web_test_url.trim().to_owned());
            if target.as_deref().is_some_and(str::is_empty) {
                self.controls.web_test_result = Some((
                    provider.id,
                    Err(i18n::t(lang, Key::WebTestUrlMissing).into()),
                ));
            } else {
                self.controls.web_test = Some((
                    provider.id,
                    crate::websearch::spawn(
                        ui.ctx(),
                        provider,
                        query,
                        target,
                        crate::websearch::DEFAULT_SEARCH_COUNT,
                    ),
                ));
            }
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::WebGuide);
        }
        if let Some(id) = remove {
            self.book.web_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Web(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    /// Speech-to-text providers. The adapter receives recorded audio through
    /// the shared Rhai HTTP layer; the test button uses a silent sample so it
    /// never opens the microphone from the settings page.
    fn voice_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.voice_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.voice_test_result = Some((id, outcome));
            self.controls.voice_test = None;
        }
        ui.heading(i18n::t(lang, Key::VoiceProvidersTitle));
        ui.label(i18n::t(lang, Key::VoiceProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::VoiceAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        changed |= labeled_input(ui, i18n::t(lang, Key::VoiceLanguage), |ui, label_id| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.book.voice_language)
                    .hint_text(i18n::t(lang, Key::VoiceLanguageAuto))
                    .desired_width(120.),
            );
            let field = field.labelled_by(label_id);
            field.changed()
        });
        ui.weak(i18n::t(lang, Key::VoiceLanguageHint));
        ui.weak(i18n::t(lang, Key::VoiceTestHint));

        let language = self.book.voice_language.clone();
        let active_id =
            crate::voice::active_provider(&self.book.voice_providers).map(|provider| provider.id);
        let test_running = self.controls.voice_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.voice_test_result.clone();
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        for provider in self.book.voice_providers.iter_mut() {
            crate::widgets::settings_card(ui, |ui| {
                labeled_row(ui, button_row_height(ui), |ui| {
                    let name =
                        ui.add(egui::TextEdit::singleline(&mut provider.name).desired_width(180.));
                    let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                    changed |= name.changed();
                    if active_id == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::VoiceActive));
                    }
                    if ui.button(i18n::t(lang, Key::VoiceTest)).clicked() {
                        test_request = Some(provider.clone());
                    }
                    let actions = adapter_actions(ui, lang, AdapterScript::Voice(provider.id));
                    open_script = open_script.or(actions.edit);
                    if actions.docs {
                        guide = true;
                    }
                    if actions.delete {
                        remove = Some(provider.id);
                    }
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.endpoint).desired_width(360.),
                    );
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.api_key)
                            .password(true)
                            .desired_width(260.),
                    );
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                if test_running == Some(provider.id) {
                    ui.weak(i18n::t(lang, Key::VoiceTestRunning));
                }
                if let Some((result_id, outcome)) = &test_result
                    && *result_id == provider.id
                {
                    match outcome {
                        Ok(text) if text.is_empty() => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                i18n::t(lang, Key::VoiceTestEmpty),
                            );
                        }
                        Ok(text) => {
                            ui.weak(format!(
                                "{}: {}",
                                i18n::t(lang, Key::VoiceTestDone),
                                text.chars().count()
                            ));
                        }
                        Err(error) => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::VoiceTestFailed),
                                    i18n::transcription_error(lang, *error)
                                ),
                            );
                        }
                    }
                }
            });
        }
        if ui.button(i18n::t(lang, Key::VoiceAddProvider)).clicked() {
            let id = self
                .book
                .voice_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .voice_providers
                .push(crate::voice::VoiceProvider::new(id));
            changed = true;
        }
        if let Some(provider) = test_request {
            self.controls.voice_test = Some((
                provider.id,
                crate::voice::spawn(ui.ctx(), provider, crate::voice::test_clip(), language),
            ));
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::VoiceGuide);
        }
        if let Some(id) = remove {
            self.book
                .voice_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Voice(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    /// Soft-wrap choice for the code/text editor. Kept next to the code theme
    /// because both only affect code rendering, never the app palette.
    fn editor_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::EditorWrapTitle));
        ui.label(i18n::t(lang, Key::EditorWrapHint));
        let current = self.book.editor_wrap;
        let mut next = current;
        for (mode, key) in [
            (crate::editor::SoftWrap::Wrap, Key::EditorWrapSoft),
            (
                crate::editor::SoftWrap::PreferLine,
                Key::EditorWrapPreferLine,
            ),
        ] {
            ui.selectable_value(&mut next, mode, i18n::t(lang, key));
        }
        if next != current {
            self.book.editor_wrap = next;
            self.persist_sessions();
        }
    }

    /// Code-block colors and LSP discovery. Deliberately separate from the app
    /// theme: changing the window palette does not touch these values.
    fn code_tab(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::CodeThemeTitle));
        ui.label(i18n::t(lang, Key::CodeThemeHint));
        let mut theme = self.book.code_theme;
        let mut preset_clicked = false;
        ui.horizontal_wrapped(|ui| {
            for kind in crate::theme::CodeThemeKind::presets() {
                if ui
                    .selectable_label(theme.kind == kind, kind.label())
                    .clicked()
                {
                    theme = crate::theme::CodeTheme::preset(kind);
                    preset_clicked = true;
                }
            }
            if theme.kind == crate::theme::CodeThemeKind::Custom {
                ui.weak(i18n::t(lang, Key::CodePresetCustom));
            }
        });
        let mut color_edited = false;
        let row = |ui: &mut egui::Ui, key: Key, color: &mut egui::Color32| {
            ui.label(i18n::t(lang, key));
            let changed = egui::color_picker::color_edit_button_srgba(
                ui,
                color,
                egui::color_picker::Alpha::Opaque,
            )
            .changed();
            ui.end_row();
            changed
        };
        egui::Grid::new("code-theme-colors")
            .num_columns(2)
            .spacing([18., 6.])
            .show(ui, |ui| {
                color_edited |= row(ui, Key::CodeColorBackground, &mut theme.background);
                color_edited |= row(ui, Key::CodeColorBorder, &mut theme.border);
                color_edited |= row(ui, Key::CodeColorSelection, &mut theme.selection);
                color_edited |= row(ui, Key::CodeColorText, &mut theme.text);
                color_edited |= row(ui, Key::CodeColorKeyword, &mut theme.keyword);
                color_edited |= row(ui, Key::CodeColorFunction, &mut theme.function);
                color_edited |= row(ui, Key::CodeColorType, &mut theme.type_name);
                color_edited |= row(ui, Key::CodeColorVariable, &mut theme.variable);
                color_edited |= row(ui, Key::CodeColorString, &mut theme.string);
                color_edited |= row(ui, Key::CodeColorNumber, &mut theme.number);
                color_edited |= row(ui, Key::CodeColorComment, &mut theme.comment);
                color_edited |= row(ui, Key::CodeColorOperator, &mut theme.operator);
                color_edited |= row(ui, Key::CodeColorDecorator, &mut theme.decorator);
            });
        if color_edited {
            theme.kind = crate::theme::CodeThemeKind::Custom;
        }
        if preset_clicked || color_edited {
            self.book.code_theme = theme;
            self.controls.code_theme_dirty = true;
            ui.ctx().request_repaint();
        }
        if self.controls.code_theme_dirty && !ui.input(|input| input.pointer.primary_down()) {
            self.persist_sessions();
            self.controls.code_theme_dirty = false;
        }

        ui.separator();
        ui.label(i18n::t(lang, Key::CodePreview));
        let sample = "fn main() {\n    let answer: i32 = 42;\n    println!(\"hello\");\n}\n";
        let highlight = crate::code_block::Highlight::lexical(Some("rust"), sample);
        ui.push_id("code-theme-preview", |ui| {
            crate::code_block::show(ui, art, theme, lang, "rust", sample, &highlight);
        });

        ui.separator();
        ui.label(i18n::t(lang, Key::CodeHighlightLexical));
    }

    /// Editable TOML settings plus the AI assistant. The file/storage is the
    /// shared source for every configuration surface; buttons here apply the
    /// same validated path used by external hot reload.
    fn config_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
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

    fn stage_config_request(&mut self, request: String) -> bool {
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

    fn orchestration_tab(&mut self, ui: &mut egui::Ui) {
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
    }

    /// Prompt tabs commit through the same TOML decoder/validator. Merge into
    /// the applied document rather than regenerating unrelated settings. A
    /// full-editor draft or a disk change always wins over this scoped save.
    pub(super) fn save_prompt(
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

    fn start_config_ai(&mut self, ctx: &egui::Context) {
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

    fn poll_config_ai(&mut self, ctx: &egui::Context) {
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
    fn install_config(
        &mut self,
        text: &str,
        write: bool,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let document = Document::parse(text)?;
        document.validate(&self.book)?;
        if write {
            self.controls.config.io.write(text)?;
        }
        document.apply(&mut self.book)?;
        self.persist_state_only();
        self.after_config_change(ctx);
        Ok(())
    }

    fn after_config_change(&mut self, ctx: &egui::Context) {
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

    fn save_config_from_editor(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let text = self.controls.config.editor.clone();
        match self.install_config(&text, true, ctx) {
            Ok(()) => {
                self.controls.config.mark_applied(text);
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

    fn reload_config_from_store(&mut self, ctx: &egui::Context) {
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

    fn apply_external_config(&mut self, text: String, ctx: &egui::Context) {
        let lang = self.book.language;
        match self.install_config(&text, false, ctx) {
            Ok(()) => {
                self.controls.config.mark_applied(text);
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
    pub(super) fn poll_config(&mut self, ctx: &egui::Context) {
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

    fn memory_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("User 记忆");
        ui.label("只有点击回答下方的加入按钮才会保存；可供其他主会话参考。");
        if self.book.user_memory.is_empty() {
            ui.weak("暂无手动记忆");
        }
        let mut remove = None;
        for (index, entry) in self.book.user_memory.iter().enumerate().rev() {
            egui::CollapsingHeader::new(memory_title(&entry.pair.question))
                .id_salt(("user-memory", index))
                .show(ui, |ui| {
                    ui.label(&entry.pair.question);
                    ui.label(&entry.pair.answer);
                    if ui.button("移除这条 User 记忆").clicked() {
                        remove = Some(index);
                    }
                });
        }
        if let Some(index) = remove {
            self.book.user_memory.remove(index);
            self.persist_sessions();
        }
        ui.separator();
        ui.heading("工作区记忆");
        for (index, workspace) in self
            .book
            .workspaces
            .iter()
            .enumerate()
            .filter(|(_, w)| w.auto_memory)
        {
            egui::CollapsingHeader::new(&workspace.title)
                .id_salt(("workspace-memory", index))
                .default_open(false)
                .show(ui, |ui| {
                    let limit = self.controls.memory_pages.entry(index).or_insert(PAGE_SIZE);
                    match self.book.workspace_memory(index, &mut *self.store, *limit) {
                        Ok(memory) if memory.is_empty() => {
                            ui.weak("暂无完成的问答");
                        }
                        Ok(memory) => {
                            let mut more = false;
                            for (group, (title, pairs)) in memory.into_iter().enumerate() {
                                more |= pairs.len() == *limit;
                                egui::CollapsingHeader::new(title)
                                    .id_salt(group)
                                    .show(ui, |ui| {
                                        for pair in pairs.iter().rev() {
                                            ui.label(&pair.question);
                                            ui.label(&pair.answer);
                                            ui.separator();
                                        }
                                    });
                            }
                            if more && ui.button("显示更早的工作区记忆").clicked() {
                                *limit += PAGE_SIZE;
                            }
                        }
                        Err(error) => {
                            ui.label(error);
                        }
                    }
                });
        }
    }

    /// Session-scoped operations (branch / fork / delegate / peer). Lives in a per-session
    /// dialog, not in the global 「更多」 view, so more-view settings stay focus-independent.
    fn session_manage(&mut self, ui: &mut egui::Ui, scale: f32) -> bool {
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

    fn delegation_ui(&mut self, ui: &mut egui::Ui, scale: f32) {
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

    fn add_workspace(&mut self, title: &str, path: &str) -> Result<(), String> {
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

    pub(super) fn workspace_root(&self, index: usize) -> Option<PathBuf> {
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

    fn refresh_workspace(&mut self, root: &std::path::Path) -> Result<(), String> {
        let snapshot = workspace_context::scan(root)?;
        self.controls
            .workspace_context
            .insert(root.to_owned(), snapshot);
        Ok(())
    }

    /// Scans the full Files tree once per root. The result (including a scan
    /// error) is cached so the pane does not touch the disk every frame.
    pub(super) fn ensure_file_tree(&mut self, root: &std::path::Path) {
        if self.controls.file_trees.contains_key(root) {
            return;
        }
        let tree = crate::file_tree::scan(root);
        self.controls.file_trees.insert(root.to_owned(), tree);
    }

    fn workspace_details(&mut self, ui: &mut egui::Ui) {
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

    fn models_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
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
    fn archive_tab(&mut self, ui: &mut egui::Ui) {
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
    fn delete_archived_dialog(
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
    fn delete_archived(&mut self, target: ArchiveDeleteTarget) {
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
    pub(super) fn apply_deletion(&mut self, deletion: &Deletion, old_active: u64) {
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

    fn shortcuts_tab(&mut self, ui: &mut egui::Ui, _scale: f32) {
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

    fn connect_provider(&mut self, index: usize, ctx: &egui::Context) {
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

    pub(super) fn session_dialog(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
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
            Dialog::PickView { .. } => i18n::t(lang, Key::PickView),
        };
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
            if ui.button(i18n::t(lang, Key::Cancel)).clicked() {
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
                    Dialog::PickView { .. } => {}
                }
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
    fn poll_folder_pick(&mut self, dialog: &mut Dialog) {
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

    fn new_node_ui(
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

    fn create_node(&mut self, draft: &mut NodeDraft, ctx: &egui::Context) -> bool {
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

    fn worktree_choice(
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
    fn repo_root(&self, index: usize) -> Option<PathBuf> {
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

    fn create_session(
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
    fn repo_root_for(&self, workspace: usize, node: Option<u64>) -> Option<PathBuf> {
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

    fn finish_create(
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

    fn merge_worktree(&mut self, index: usize, ctx: &egui::Context) {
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

    fn git_busy(&self) -> bool {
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
    fn start_git(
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

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_git(&mut self) {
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

/// Commit a regeneration to its exact transcript position. A historical
/// alternative cannot change the context on which later turns were based.
fn save_regenerated_reply(
    store: &mut dyn SessionStore,
    thread: u64,
    position: usize,
    pending: &mut Pending,
    answer: String,
    completed: bool,
    lang: Lang,
) -> Result<(StoredPair, bool), String> {
    let changed = || i18n::t(lang, Key::RegenerateTargetChanged).to_owned();
    let len = store.len(thread)?;
    if position >= len {
        return Err(changed());
    }
    let mut original = store
        .page(thread, position + 1, 1)?
        .pop()
        .ok_or_else(changed)?;
    if original.question != pending.question || !original.attachments.is_empty() {
        return Err(changed());
    }
    let promote = completed && position + 1 == len;
    original.add_reply_version(pending.reply_version(answer), promote);
    store.replace(thread, position, &original)?;
    Ok((original, promote))
}

fn finish_regeneration(
    store: &mut dyn SessionStore,
    view: &mut Conversation,
    thread: u64,
    position: usize,
    mut pending: Pending,
    result: Result<String, ProviderError>,
    lang: Lang,
) -> (Result<(), String>, bool) {
    let not_saved = |error| format!("{}: {error}", i18n::t(lang, Key::ReplyNotSaved));
    match result {
        Ok(answer) if !answer.trim().is_empty() => {
            match save_regenerated_reply(store, thread, position, &mut pending, answer, true, lang)
            {
                Ok((pair, promote)) => {
                    view.update_regeneration(position, pair, !promote);
                    (Ok(()), promote)
                }
                Err(error) => (Err(not_saved(error)), false),
            }
        }
        Ok(_) => (Err(i18n::t(lang, Key::RegenerateEmptyReply).into()), false),
        Err(error) => {
            let failed = i18n::t(lang, Key::RequestFailed);
            let mut message = format!("{failed}: {}", error.message);
            if !pending.progress.is_empty() || pending.reasoning.is_some() {
                pending.notices.push(ReplyNotice {
                    kind: NoticeKind::ReplyFailed,
                    subject: String::new(),
                    detail: String::new(),
                });
                let text = mem::take(&mut pending.progress);
                match save_regenerated_reply(
                    store,
                    thread,
                    position,
                    &mut pending,
                    text,
                    false,
                    lang,
                ) {
                    Ok((pair, _)) => view.update_regeneration(position, pair, true),
                    Err(error) => message.push_str(&format!("\n{}", not_saved(error))),
                }
            }
            (Err(message), false)
        }
    }
}

fn memory_title(text: &str) -> String {
    let mut chars = text.lines().next().unwrap_or_default().chars();
    let mut label: String = chars.by_ref().take(42).collect();
    if chars.next().is_some() {
        label.push('…');
    }
    if label.is_empty() {
        "（空标题）".into()
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Palette, load_art};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn web_search_plan_follows_the_toggle_model_mode_and_providers() {
        let mut providers = crate::websearch::default_web_providers();
        providers[0].api_key = "tavily-key".into();
        let plan = Harness::conversation_search(true, false, &providers)
            .expect("a configured search provider is enough")
            .expect("real models with the toggle on must get the search tool");
        assert_eq!(plan.provider.id, 1);
        assert!(
            Harness::conversation_search(false, false, &providers)
                .unwrap()
                .is_none(),
            "the toggle must gate the tool"
        );
        assert!(
            Harness::conversation_search(true, true, &providers)
                .unwrap()
                .is_none(),
            "the demo provider never performs network search"
        );
        assert!(
            Harness::conversation_search(true, false, &[])
                .expect_err("enabled search without providers must be reported")
                .contains("没有搜索提供方")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn main_composer_can_stage_config_requests_without_sending_chat_or_toml() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let thread = app.active_thread();
        app.controls.attachments.insert(
            thread,
            vec![Attachment::text("draft.txt", 4, "text", false)],
        );
        app.draft = "/config set a second reviewer".into();
        app.send_draft(&ctx);
        assert!(app.controls.show_more);
        assert_eq!(app.controls.tab, Tab::Config);
        assert_eq!(app.controls.config.ai_request, "set a second reviewer");
        assert!(!app.controls.jobs.is_active(thread));
        assert!(app.controls.config.ai.is_none());
        assert_eq!(app.controls.attachments[&thread].len(), 1);
        assert!(app.draft.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn provider_failure_keeps_history_and_the_failed_turn_visible_and_retryable() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let parent = app.selected;
        let index = app
            .book
            .delegate(
                parent,
                "Child".into(),
                Permission::Plan,
                |_| false,
                &mut *app.store,
            )
            .unwrap();
        app.conversations.push(Conversation::default());
        app.select_session(index);
        let thread = app.active_thread();
        let old = Pair::new("Earlier question", "Earlier answer").stored();
        app.store.append(thread, &old).unwrap();
        app.ensure_history();

        let queue = app.controls.queues.entry(thread).or_default();
        assert!(queue.push("Leave this queued".into(), Vec::new()).is_ok());
        let file = Attachment::text("retry.txt", 4, "text", false);
        for (question, progress) in [
            ("Failed before output", ""),
            ("Failed during output", "Visible partial reply"),
        ] {
            app.draft.clear();
            app.controls.pending.insert(
                thread,
                Pending {
                    question: question.into(),
                    attachments: vec![file.name.clone()],
                    files: vec![file.clone()],
                    ..Default::default()
                },
            );
            let mut events = Vec::new();
            if !progress.is_empty() {
                events.push(JobEvent {
                    thread,
                    update: JobUpdate::Token(progress.into()),
                });
            }
            events.push(JobEvent {
                thread,
                update: JobUpdate::Finished(Err(ProviderError {
                    kind: ErrorKind::Disconnected,
                    message: "loopback failure".into(),
                })),
            });
            app.apply_job_events(events, &ctx);
            assert!(!app.controls.pending.contains_key(&thread));
            assert_eq!(app.draft, question);
            assert_eq!(app.controls.attachments[&thread].len(), 1);
            assert_eq!(app.controls.attachments[&thread][0].bytes, file.bytes);
            assert!(
                matches!(&app.status, Notice::Error(message) if message.contains("loopback failure"))
            );
        }
        assert_eq!(app.active_thread(), thread);
        assert!(
            app.panes
                .find_view(&crate::PaneContent::Conversation)
                .is_some()
        );
        assert!(app.controls.queues[&thread].paused);
        app.poll_sessions(&ctx);
        assert!(!app.controls.jobs.is_active(thread));
        assert_eq!(app.controls.queues[&thread].len(), 1);
        let view = &app.conversations[index];
        assert!(matches!(
            view.task_status,
            TaskStatus::Completed {
                outcome: Outcome::Failure,
                ..
            }
        ));
        assert_eq!(view.llm_connection, Some(LlmConnection::Disconnected));
        assert_eq!(app.book.sessions[parent].thread().messages().count(), 0);

        let history = app.store.page(thread, 3, 3).unwrap();
        assert_eq!(history[0], old);
        assert!(history[1..].iter().all(StoredPair::failed));
        assert!(history[1].answer.is_empty());
        assert_eq!(history[2].answer, "Visible partial reply");
        let context = app
            .book
            .context(index, &mut *app.store, "Retry", None, None, false)
            .unwrap();
        assert_eq!(
            context,
            [
                (provider::Role::User, old.question),
                (provider::Role::Assistant, old.answer),
                (provider::Role::User, "Retry".into())
            ]
        );
        assert!(app.book.compact(index, &mut *app.store).unwrap());
        let compacted = app
            .book
            .context(index, &mut *app.store, "Retry", None, None, false)
            .unwrap();
        assert!(
            compacted.iter().all(
                |(_, text)| !text.contains("Failed") && !text.contains("Visible partial reply")
            )
        );

        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = egui::vec2(1100., 900.);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| app.chat(ui, &art, crate::WindowLayout::new(size, 0., 0.)),
        );
        output.textures_delta.clear();
        let painted = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if shape.clip_rect.intersects(text.visual_bounding_rect()) =>
                {
                    Some(text.galley.text())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        for text in [
            "Earlier answer",
            "Failed before output",
            "Visible partial reply",
            i18n::t(app.book.language, Key::ReplyFailed),
        ] {
            assert!(painted.contains(text), "missing {text:?} from {painted:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regeneration_promotes_only_the_latest_turn_and_never_rewrites_prefix_turns() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let index = app.selected;
        let thread = app.active_thread();
        // Start from an empty transcript; Harness::new seeds one demo pair.
        app.store.remove(thread).unwrap();
        for (question, answer) in [("q0", "a0"), ("q1", "a1"), ("q2", "a2")] {
            app.store
                .append(thread, &Pair::new(question, answer).stored())
                .unwrap();
        }
        let pending = |position: usize, question: &str, answer: &str| {
            let mut pending = Pending {
                question: question.into(),
                regenerates: Some(position),
                ..Pending::default()
            };
            pending.progress = answer.into();
            pending
        };

        // A historical retry keeps the adopted answer so later turns keep the
        // same prefix they were generated against.
        let mut view = Conversation::default();
        view.load_latest(0, app.store.page(thread, 3, 3).unwrap());
        let (result, promote) = finish_regeneration(
            &mut *app.store,
            &mut view,
            thread,
            1,
            pending(1, "q1", "fresh historical"),
            Ok("fresh historical".into()),
            crate::i18n::Lang::Zh,
        );
        assert!(result.is_ok());
        assert!(!promote);
        assert_eq!(view.pairs[1].answer, "a1");
        let saved = app.store.page(thread, 2, 1).unwrap().pop().unwrap();
        assert_eq!(saved.answer, "a1");
        assert_eq!(saved.alternatives.len(), 1);
        assert_eq!(saved.alternatives[0].answer, "fresh historical");

        // Regenerating the last turn makes the new reply current and retains
        // the old one as a read-only alternative.
        let mut view = Conversation::default();
        view.load_latest(0, app.store.page(thread, 3, 3).unwrap());
        let (result, promote) = finish_regeneration(
            &mut *app.store,
            &mut view,
            thread,
            2,
            pending(2, "q2", "fresh latest"),
            Ok("fresh latest".into()),
            crate::i18n::Lang::Zh,
        );
        assert!(result.is_ok());
        assert!(promote);
        assert_eq!(view.pairs[2].answer, "fresh latest");
        assert_eq!(view.pairs[2].stored().alternatives[0].answer, "a2");
        let saved = app.store.page(thread, 3, 1).unwrap().pop().unwrap();
        assert_eq!(saved.answer, "fresh latest");
        assert_eq!(saved.alternatives.len(), 1);
        assert_eq!(saved.alternatives[0].answer, "a2");

        // A changed target is refused instead of overwriting another turn.
        let (result, promote) = finish_regeneration(
            &mut *app.store,
            &mut Conversation::default(),
            thread,
            0,
            pending(0, "q1", "wrong target"),
            Ok("wrong target".into()),
            crate::i18n::Lang::Zh,
        );
        assert!(result.is_err());
        assert!(!promote);
        assert_eq!(app.store.page(thread, 1, 1).unwrap()[0].answer, "a0");
        assert!(app.conversations[index].pairs.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regeneration_requires_a_real_model_without_attachments_or_a_busy_queue() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let index = app.selected;
        let thread = app.active_thread();
        app.store.remove(thread).unwrap();
        app.store
            .append(thread, &Pair::new("q", "a").stored())
            .unwrap();
        app.ensure_history();
        assert_eq!(app.conversations[index].pairs.len(), 1);
        let demo = app.regenerate(index, 0, &ctx).unwrap_err();
        assert_eq!(demo, i18n::t(app.book.language, Key::RegenerateRealModel));

        app.book.sessions[index].config.model =
            crate::provider::ModelKey::new("https://x.test/v1", "m");
        app.conversations[index].pairs[0].attachments = vec!["note.txt".into()];
        let files = app.regenerate(index, 0, &ctx).unwrap_err();
        assert_eq!(
            files,
            i18n::t(app.book.language, Key::RegenerateMissingAttachments)
        );

        app.conversations[index].pairs[0].attachments.clear();
        app.controls
            .queues
            .entry(thread)
            .or_default()
            .push("queued".into(), Vec::new())
            .ok()
            .unwrap();
        let busy = app.regenerate(index, 0, &ctx).unwrap_err();
        assert_eq!(busy, i18n::t(app.book.language, Key::RegenerateBusy));
        assert!(!app.controls.jobs.is_active(thread));
        assert!(app.controls.pending.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn paging_and_background_reply_stay_on_their_original_branches() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let original = app.active_thread();
        for n in 0..(PAGE_SIZE * 2 + 3) {
            app.store
                .append(
                    original,
                    &StoredPair {
                        question: format!("Question {n}"),
                        alternatives: Vec::new(),
                        answer: "Answer".into(),
                        reasoning: None,
                        bookmarked: false,
                        hidden: false,
                        attachments: Vec::new(),
                        created_at: None,
                        sources: Vec::new(),
                        notices: Vec::new(),
                    },
                )
                .unwrap();
        }
        app.ensure_history();
        assert_eq!(app.conversations[3].pairs.len(), PAGE_SIZE);
        assert!(app.conversations[3].first > 0);
        assert!(app.book.compact(3, &mut *app.store).unwrap());
        for _ in 0..3 {
            app.load_earlier(3);
        }
        assert_eq!(app.conversations[3].first, 0);
        assert_eq!(app.conversations[3].pairs[0].question, QUESTION);
        app.draft = "只属于原分支的回复".into();
        app.send_draft(&ctx);
        app.poll_sessions(&ctx);
        assert_eq!(app.conversations[3].task_status, TaskStatus::Working);
        app.book.fork(3, "fork".into(), &mut *app.store).unwrap();
        app.switch_view(original);
        let fork = app.active_thread();
        for _ in 0..4 {
            app.poll_sessions(&ctx);
        }
        let original_end = app.store.len(original).unwrap();
        assert_eq!(original_end, app.store.len(fork).unwrap() + 1);
        assert_eq!(
            app.store.page(original, original_end, 1).unwrap()[0].question,
            "只属于原分支的回复"
        );
        assert_eq!(
            app.controls.parked[&original].task_status,
            TaskStatus::Completed {
                outcome: Outcome::Success,
                seen: false
            }
        );
        assert_eq!(app.conversations[3].task_status, TaskStatus::Idle);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_creation_buttons_keep_their_own_scope() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.add_workspace("Project A", "").unwrap();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(crate::SIDEBAR_WIDTH, 780.));
        let render = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.sidebar(ui, &art);
                    app.session_dialog(ui, &art);
                },
            );
            out.textures_delta.clear();
            out
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            render(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            render(app, vec![press(false)]);
        };
        let find_text = |out: &egui::FullOutput, label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"))
        };
        let output = render(&mut app, vec![]);
        let plus = |out: &egui::FullOutput, title: &str| {
            let title = find_text(out, title);
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id() => {
                        let rect = mesh.calc_bounds();
                        (rect.y_range().contains(title.center().y) && rect.left() > title.right())
                            .then(|| rect.center())
                    }
                    _ => None,
                })
                .expect("each title has its own adjacent plus")
        };
        assert_eq!(output.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id())).count(), 6);
        click(&mut app, plus(&output, "Workspace"));
        assert!(matches!(
            app.controls.dialog,
            Some(Dialog::NewWorkspace { .. })
        ));
        assert!(app.workspace_open);
        assert_eq!(app.book.workspaces.len(), 3);
        app.controls.dialog = None;
        render(&mut app, vec![]);
        click(&mut app, plus(&output, "Project A"));
        assert!(matches!(
            app.controls.dialog,
            Some(Dialog::NewSession { workspace: 2, .. })
        ));
        assert!(!app.controls.collapsed_workspaces.contains(&2));
        app.controls.dialog = None;
        // The second plus after a named workspace creates a structural node.
        let project = find_text(&output, "Project A");
        let mut workspace_pluses = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id() => {
                    let rect = mesh.calc_bounds();
                    (rect.y_range().contains(project.center().y) && rect.left() > project.right())
                        .then(|| rect.center())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        workspace_pluses.sort_by(|left, right| left.x.total_cmp(&right.x));
        assert_eq!(
            workspace_pluses.len(),
            2,
            "session and node creation are separate"
        );
        click(&mut app, workspace_pluses[1]);
        assert!(matches!(app.controls.dialog, Some(Dialog::NewNode(_))));
        app.controls.dialog = None;
        // A direct workspace session has no Git worktree choice.
        click(&mut app, workspace_pluses[0]);
        let direct = render(&mut app, vec![]);
        assert!(!direct.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("worktree"))));
        app.controls.dialog = None;
        app.choose_chat(CHAT_NAMES.len(), false);
        render(&mut app, vec![]);
        click(&mut app, plus(&output, "Chat"));
        assert!(matches!(
            app.controls.dialog,
            Some(Dialog::NewSession {
                workspace: CHAT_CONTAINER,
                ..
            })
        ));
        assert!(app.chats_open);
        let out = render(&mut app, vec![]);
        assert!(!out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("worktree"))));
        render(&mut app, vec![]);
        click(&mut app, find_text(&out, "创建 Chat 会话").center());
        assert_eq!(app.book.sessions[app.selected].workspace, CHAT_CONTAINER);
        let mut composer = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let height = ui.available_height();
                app.composer(ui, &art, height)
            },
        );
        composer.textures_delta.clear();
        assert!(!composer.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures["git-merge"].id())));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn more_theme_cards_clip_to_the_content_margin() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        output.textures_delta.clear();
        let body_right = bounds.right() - 14.;
        let card_clip = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Mocha" => {
                    Some(shape.clip_rect.right())
                }
                _ => None,
            })
            .expect("the horizontally scrolled Mocha card is painted");
        assert!(
            card_clip <= body_right + 0.5,
            "theme cards must clip at the content margin, not the window edge: {card_clip} > {body_right}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn desktop_tab_warns_and_matches_the_platform() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        app.controls.tab = Tab::Desktop;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        output.textures_delta.clear();
        let texts: Vec<&str> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        let lang = app.book.language;
        let has = |needle: &str| texts.iter().any(|text| text.contains(needle));
        assert!(has(i18n::t(lang, Key::DesktopTitle)));
        // The privacy warning is the core consent signal; it must be visible.
        assert!(has(i18n::t(lang, Key::DesktopWarning)));
        #[cfg(not(target_arch = "wasm32"))]
        assert!(
            has(i18n::t(lang, Key::DesktopEnable)),
            "the native settings page must offer the opt-in toggle"
        );
        #[cfg(target_arch = "wasm32")]
        assert!(
            has(i18n::t(lang, Key::DesktopUnavailable)),
            "the browser must state that the desktop tool is unavailable"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn roomy_surfaces_use_app_type_not_egui_defaults() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 500.));
        let size_of = |out: &egui::FullOutput, text: &str| -> f32 {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == text => {
                        t.galley.job.sections.first().map(|s| s.format.font_id.size)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {text}"))
        };
        let run = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    if app.controls.show_more {
                        app.more_screen(ui, &art, bounds);
                    }
                    app.session_dialog(ui, &art);
                },
            );
            out.textures_delta.clear();
            out
        };
        app.controls.show_more = true;
        let more = run(&mut app, vec![]);
        assert_eq!(size_of(&more, "更多"), 21.);
        assert_eq!(size_of(&more, "记忆"), 16.);
        app.controls.show_more = false;
        app.controls.dialog = Some(Dialog::NewSession {
            workspace: CHAT_CONTAINER,
            node: None,
            title: String::new(),
        });
        run(&mut app, vec![]);
        let dialog = run(&mut app, vec![]);
        assert_eq!(size_of(&dialog, "创建会话"), 21.);
        assert_eq!(size_of(&dialog, "创建 Chat 会话"), 16.);
        app.controls.dialog = None;

        // Popup lists (and their submenus) inherit the roomy menu style.
        let menu_ctx = egui::Context::default();
        crate::theme::apply_ui_font_size(&menu_ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
        let trigger = std::cell::Cell::new(egui::Rect::NOTHING);
        let menu_style = std::cell::RefCell::new(None);
        let menu = |events| {
            let mut out = menu_ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("More");
                    trigger.set(response.rect);
                    show_menu(&response, 1., |ui| {
                        *menu_style.borrow_mut() = Some(ui.style().clone());
                        let _ = ui.button("恢复已归档对话");
                    });
                },
            );
            out.textures_delta.clear();
            out
        };
        menu(vec![]);
        let pos = trigger.get().center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        menu(vec![egui::Event::PointerMoved(pos), press(true)]);
        menu(vec![press(false)]);
        let style = menu_style.borrow().clone().expect("menu did not open");
        assert_eq!(style.text_styles[&egui::TextStyle::Button].size, 16.);
        assert_eq!(style.text_styles[&egui::TextStyle::Body].size, 16.);
        assert_eq!(style.spacing.item_spacing.y, 4.);
        assert_eq!(style.spacing.button_padding, egui::vec2(10., 6.));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_toggle_uses_configured_light_and_dark_themes() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        app.book.theme = crate::theme::ThemeKind::DefaultLight;
        app.theme_kind = crate::theme::ThemeKind::DefaultLight;
        app.book.light_theme = crate::theme::ThemeKind::Latte;
        app.book.dark_theme = crate::theme::ThemeKind::Mocha;
        app.toggle_light_dark(&ctx, &art);
        assert_eq!(app.theme_kind, crate::theme::ThemeKind::Mocha);
        assert_eq!(app.book.theme, crate::theme::ThemeKind::Mocha);
        app.toggle_light_dark(&ctx, &art);
        assert_eq!(app.theme_kind, crate::theme::ThemeKind::Latte);
        assert_eq!(app.book.theme, crate::theme::ThemeKind::Latte);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn code_tab_edits_the_code_theme_without_touching_the_app_theme() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        app.controls.tab = Tab::Code;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 1500.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.more_screen(ui, &art, bounds),
            );
            out.textures_delta.clear();
            out
        };
        let output = frame(&mut app, vec![]);
        let text = |needle: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
        };
        for label in ["代码块主题", "Paper", "Ink", "关键字", "代码块"] {
            assert!(text(label).is_some(), "missing code tab label {label:?}");
        }
        assert_eq!(app.book.code_theme.kind, crate::theme::CodeThemeKind::Paper);
        let ink = text("Ink").expect("Ink preset");
        let press = |pressed| egui::Event::PointerButton {
            pos: ink,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(ink), press(true)]);
        frame(&mut app, vec![press(false)]);
        assert_eq!(app.book.code_theme.kind, crate::theme::CodeThemeKind::Ink);
        assert_eq!(app.book.theme, crate::theme::ThemeKind::DefaultLight);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn transcript_append_keeps_existing_text_separate() {
        let mut draft = String::new();
        push_transcript(&mut draft, "你好");
        assert_eq!(draft, "你好");
        push_transcript(&mut draft, "世界");
        assert_eq!(draft, "你好 世界");
        let mut spaced = "已经有空格 ".to_owned();
        push_transcript(&mut spaced, "继续");
        assert_eq!(spaced, "已经有空格 继续");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn voice_tab_lists_providers_and_opens_voice_views() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        app.controls.tab = Tab::Voice;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720., 1600.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.more_screen(ui, &art, bounds),
            );
            out.textures_delta.clear();
            out
        };
        let find = |out: &egui::FullOutput, needle: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == needle => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {needle}"))
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };

        let output = frame(&mut app, vec![]);
        for label in [
            "语音输入提供方",
            "OpenAI Whisper",
            "Deepgram Listen",
            "识别语言",
            "添加语音提供方",
        ] {
            assert!(
                output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == label)),
                "missing voice tab label {label:?}"
            );
        }
        click(&mut app, find(&output, "语音适配器编写规则"));
        assert_eq!(app.pending_view, Some(crate::PaneContent::VoiceGuide));
        assert!(!app.controls.show_more);

        app.controls.show_more = true;
        app.controls.tab = Tab::Voice;
        let output = frame(&mut app, vec![]);
        click(&mut app, find(&output, "编辑 Rhai 适配脚本"));
        assert_eq!(
            app.pending_view,
            Some(crate::PaneContent::AdapterScript(AdapterScript::Voice(1)))
        );
        assert!(!app.controls.show_more);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_adapter_tab_opens_its_shared_editor_and_guide() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.book
            .doc_providers
            .push(crate::documents::DocProvider::new(1));
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720., 1600.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.more_screen(ui, &art, bounds),
            );
            out.textures_delta.clear();
            out
        };
        let find = |out: &egui::FullOutput, needle: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == needle => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {needle}"))
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };

        let web_id = app.book.web_providers[0].id;
        let image_id = app.book.image_providers[0].id;
        for (tab, guide, script) in [
            (
                Tab::Web,
                crate::PaneContent::WebGuide,
                AdapterScript::Web(web_id),
            ),
            (
                Tab::Voice,
                crate::PaneContent::VoiceGuide,
                AdapterScript::Voice(1),
            ),
            (
                Tab::Images,
                crate::PaneContent::ImageGuide,
                AdapterScript::Image(image_id),
            ),
            (
                Tab::Docs,
                crate::PaneContent::DocGuide,
                AdapterScript::Document(1),
            ),
        ] {
            app.controls.show_more = true;
            app.controls.tab = tab;
            app.pending_view = None;
            let output = frame(&mut app, vec![]);
            for label in ["编辑 Rhai 适配脚本", "适配器文档", "删除"] {
                assert!(
                    output.shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Text(text) if text.galley.text() == label)),
                    "{tab:?} is missing adapter action {label:?}"
                );
            }
            click(&mut app, find(&output, "适配器文档"));
            assert_eq!(app.pending_view, Some(guide), "{tab:?} docs button");
            assert!(!app.controls.show_more);
            app.controls.show_more = true;
            let output = frame(&mut app, vec![]);
            click(&mut app, find(&output, "编辑 Rhai 适配脚本"));
            let content = crate::PaneContent::AdapterScript(script);
            assert_eq!(
                app.pending_view.as_ref(),
                Some(&content),
                "{tab:?} script button"
            );
            assert!(!app.controls.show_more);
            // The main dock processes the queued request on the first frame
            // back from More and draws the new editor on the following frame.
            for _ in 0..2 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(bounds),
                        ..Default::default()
                    },
                    |ui| app.paint_panes(ui, &art, bounds),
                );
                output.textures_delta.clear();
            }
            assert_eq!(
                app.panes
                    .focused_id()
                    .and_then(|id| app.panes.content_of(id)),
                Some(content)
            );
            assert!(app.script_docs.contains_key(&script));
            app.discard_adapter_script(script);
        }

        app.controls.show_more = true;
        app.controls.tab = Tab::Images;
        let count = app.book.image_providers.len();
        let output = frame(&mut app, vec![]);
        click(&mut app, find(&output, i18n::t(Lang::Zh, Key::AddProvider)));
        assert_eq!(app.book.image_providers.len(), count + 1);
        let output = frame(&mut app, vec![]);
        click(&mut app, find(&output, "删除"));
        assert_eq!(app.book.image_providers.len(), count);
        assert!(
            !app.book
                .image_providers
                .iter()
                .any(|provider| provider.id == image_id)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pending_notices_are_persisted_and_reloaded_with_the_answer() {
        use crate::attachment_flow::{NoticeKind, ReplyNotice};

        let notice = ReplyNotice {
            kind: NoticeKind::ImageFallback,
            subject: "shot.png".into(),
            detail: "OpenAI-compatible Vision".into(),
        };
        let pending = Pending {
            question: "What is this?".into(),
            regenerates: None,
            attachments: vec!["shot.png".into()],
            files: Vec::new(),
            sources: Vec::new(),
            notices: vec![notice.clone()],
            progress: "partial".into(),
            reasoning: None,
        };
        let stored = pending.stored("answer".into());
        assert_eq!(stored.notices.as_slice(), std::slice::from_ref(&notice));
        assert_eq!(stored.attachments, ["shot.png"]);
        let pair = crate::conversation::Pair::from(stored);
        assert_eq!(pair.notices, [notice]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn more_navigates_and_create_can_be_cancelled_or_skip_worktree() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 500.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    if app.controls.show_more {
                        app.more_screen(ui, &art, bounds);
                    } else {
                        app.profile_controls(ui, &art);
                    }
                    app.session_dialog(ui, &art);
                },
            );
            out.textures_delta.clear();
            out
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };
        let icon = |out: egui::FullOutput, name: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                        Some(mesh.calc_bounds().center())
                    }
                    _ => None,
                })
                .expect("navigation icon is painted")
        };
        let more = icon(frame(&mut app, vec![]), "more-horizontal");
        let selected = app.active_thread();
        click(&mut app, more);
        assert!(app.controls.show_more);
        assert!(!egui::Popup::is_any_open(&ctx));
        let back = icon(frame(&mut app, vec![]), "arrow-left");
        click(&mut app, back);
        assert!(!app.controls.show_more);
        assert_eq!(app.active_thread(), selected);

        let text = |out: egui::FullOutput, label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("creation dialog is painted")
        };
        let text_last = |out: egui::FullOutput, label: &str| {
            out.shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .next_back()
                .expect("dialog button is painted")
        };
        let before = app.book.sessions.len();
        app.open_new_session(1);
        frame(&mut app, vec![]);
        let cancel = text(frame(&mut app, vec![]), "取消");
        click(&mut app, cancel);
        assert!(app.controls.dialog.is_none());
        assert_eq!(app.book.sessions.len(), before);
        // Only a Repo Node offers a worktree; a direct workspace session does not.
        app.open_new_session(1);
        frame(&mut app, vec![]);
        let create = text_last(frame(&mut app, vec![]), "创建会话");
        click(&mut app, create);
        assert_eq!(app.book.sessions.len(), before + 1);
        assert_eq!(app.book.sessions[app.selected].workspace, 1);
        assert_eq!(app.book.sessions[app.selected].node, None);
        assert!(app.book.sessions[app.selected].worktree.is_none());
        assert_eq!(
            app.book.sessions[app.selected].config,
            app.book.default_config
        );

        let node = app
            .book
            .add_node(1, "Repo Node", "repo", "内置提示词", true)
            .unwrap();
        let before = app.book.sessions.len();
        app.open_new_session_in_node(1, node);
        frame(&mut app, vec![]);
        let skip = text(frame(&mut app, vec![]), "不创建 worktree");
        click(&mut app, skip);
        assert_eq!(app.book.sessions.len(), before + 1);
        assert_eq!(app.book.sessions[app.selected].workspace, 1);
        assert_eq!(app.book.sessions[app.selected].node, Some(node));
        assert!(app.book.sessions[app.selected].worktree.is_none());
    }

    /// The More archive tab lists archived workspaces and sessions and can
    /// restore everything without touching any transcripts.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn archive_tab_restores_workspaces_and_sessions() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        app.controls.tab = Tab::Archive;
        app.book.workspaces[1].archived = true;
        app.book.sessions[0].archived = true;
        let node = app
            .book
            .add_node(1, "Core", "crates/core", "node prompt", false)
            .unwrap();
        app.book.archive_node(node);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 1200.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.more_screen(ui, &art, bounds),
            );
            out.textures_delta.clear();
            out
        };
        frame(&mut app, vec![]);
        let output = frame(&mut app, vec![]);
        let painted: String = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            painted.contains(i18n::t(app.book.language, Key::ArchiveNodes)),
            "archived nodes are listed in More: {painted}"
        );
        let label = i18n::t(app.book.language, Key::ArchiveRestoreAll);
        let row = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("restore-all button is painted");
        let pos = row.center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(&mut app, vec![press(false)]);
        assert!(!app.book.workspaces[1].archived);
        assert!(!app.book.sessions[0].archived);
        assert!(!app.book.archived_nodes.contains(&node));
    }

    /// The archive tab can permanently delete a session after an explicit
    /// The transcript is removed from the store, not hidden.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn archive_tab_permanently_deletes_a_session() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let removed_thread = app.book.sessions[0].thread().id;
        app.book.sessions[0].archived = true;
        app.selected = 0;
        app.selected_chats = vec![0];
        app.controls.show_more = true;
        app.controls.tab = Tab::Archive;
        let before = app.book.sessions.len();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.more_screen(ui, &art, bounds);
                    app.session_dialog(ui, &art);
                },
            );
            out.textures_delta.clear();
            out
        };
        let text_pos = |out: egui::FullOutput, label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("button {label:?} is painted"))
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };

        let delete = text_pos(
            frame(&mut app, vec![]),
            i18n::t(app.book.language, Key::ArchiveDelete),
        );
        click(&mut app, delete);
        assert!(matches!(
            app.controls.dialog,
            Some(Dialog::DeleteArchived {
                target: ArchiveDeleteTarget::Session(0)
            })
        ));
        let confirm = text_pos(
            frame(&mut app, vec![]),
            i18n::t(app.book.language, Key::ArchiveDeleteConfirm),
        );
        click(&mut app, confirm);
        assert!(app.controls.dialog.is_none());
        assert_eq!(app.book.sessions.len(), before - 1);
        assert_eq!(app.conversations.len(), app.book.sessions.len());
        assert_eq!(app.store.len(removed_thread).unwrap(), 0);
        assert!(
            app.book.sessions.get(app.selected).is_some(),
            "selection must be remapped after deletion"
        );
        assert!(
            !app.book.sessions.iter().any(|session| session
                .threads
                .iter()
                .any(|thread| thread.id == removed_thread)),
            "the deleted thread is gone from the book"
        );
    }

    /// Archived nodes are listed in More and can be permanently deleted with
    /// their sessions; the transcript is removed from the store.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn archive_tab_restores_and_permanently_deletes_a_node() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let node = app
            .book
            .add_node(1, "Core", "crates/core", "node prompt", false)
            .unwrap();
        let id = app.book.reserve(&mut *app.store).unwrap();
        let thread = id;
        app.book
            .create(1, Some(node), "Node session".into(), id, None);
        app.conversations.push(Conversation::default());
        let before = app.book.sessions.len();
        app.book.archive_node(node);
        app.controls.show_more = true;
        app.controls.tab = Tab::Archive;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.more_screen(ui, &art, bounds);
                    app.session_dialog(ui, &art);
                },
            );
            out.textures_delta.clear();
            out
        };
        let text_pos = |out: egui::FullOutput, label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("button {label:?} is painted"))
        };
        let click = |app: &mut Harness, pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };
        let output = frame(&mut app, vec![]);
        let painted: String = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            painted.contains(i18n::t(app.book.language, Key::ArchiveNodes)),
            "nodes have their own archive section: {painted}"
        );
        assert!(
            painted.contains("Core"),
            "the archived node is listed: {painted}"
        );

        // Restore first, then archive again and permanently delete.
        let restore = text_pos(
            frame(&mut app, vec![]),
            i18n::t(app.book.language, Key::ArchiveRestore),
        );
        click(&mut app, restore);
        assert!(!app.book.is_node_archived(node));
        assert!(app.book.is_visible(app.book.sessions.len() - 1));
        app.book.archive_node(node);
        let delete = text_pos(
            frame(&mut app, vec![]),
            i18n::t(app.book.language, Key::ArchiveDelete),
        );
        click(&mut app, delete);
        assert!(matches!(
            app.controls.dialog,
            Some(Dialog::DeleteArchived {
                target: ArchiveDeleteTarget::Node {
                    workspace: 1,
                    node: target
                }
            }) if target == node
        ));
        let confirm = text_pos(
            frame(&mut app, vec![]),
            i18n::t(app.book.language, Key::ArchiveDeleteConfirm),
        );
        click(&mut app, confirm);
        assert!(app.controls.dialog.is_none());
        assert!(!app.book.archived_nodes.contains(&node));
        assert!(app.book.node(1, Some(node)).is_none());
        assert_eq!(app.book.sessions.len(), before - 1);
        assert_eq!(app.conversations.len(), app.book.sessions.len());
        assert_eq!(app.store.len(thread).unwrap(), 0);
        assert!(app.controls.tab == Tab::Archive && app.controls.show_more);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn font_size_row_text_centers_align() {
        let ctx = egui::Context::default();
        crate::theme::apply_ui_font_size(&ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 300.),
                )),
                ..Default::default()
            },
            |ui| {
                crate::roomy_style(ui.style_mut(), 1.);
                labeled_row(ui, button_row_height(ui), |ui| {
                    ui.label(i18n::t(Lang::Zh, Key::FontSize));
                    for (key, _) in [
                        (Key::FontSizeSmall, 14.),
                        (Key::FontSizeStandard, 16.),
                        (Key::FontSizeLarge, 18.),
                        (Key::FontSizeExtraLarge, 20.),
                    ] {
                        let _ = ui.selectable_label(false, i18n::t(Lang::Zh, key));
                    }
                });
            },
        );
        out.textures_delta.clear();
        let centers: Vec<(String, f32)> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.visual_bounding_rect().center().y,
                )),
                _ => None,
            })
            .collect();
        let label = centers
            .iter()
            .find(|(text, _)| text == i18n::t(Lang::Zh, Key::FontSize))
            .map(|(_, y)| *y)
            .expect("font size label");
        for (key, _) in [(Key::FontSizeSmall, ()), (Key::FontSizeStandard, ())] {
            let text = i18n::t(Lang::Zh, key);
            let y = centers
                .iter()
                .find(|(center, _)| center == text)
                .map(|(_, y)| *y)
                .expect("font size option");
            assert!(
                (label - y).abs() < 0.5,
                "font-size row centers must align: {label} vs {y} for {text}"
            );
        }
    }

    /// The More view exposes the UI font presets; choosing one must update the
    /// persisted book and the app-wide text styles, not just this screen.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn font_presets_change_the_global_style_and_persist() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        app.controls.show_more = true;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.more_screen(ui, &art, bounds),
            );
            out.textures_delta.clear();
            out
        };
        frame(&mut app, vec![]);
        let label = i18n::t(app.book.language, Key::FontSizeExtraLarge);
        let row = frame(&mut app, vec![])
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("font preset is painted");
        let pos = row.center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(&mut app, vec![press(false)]);
        assert_eq!(app.book.font_size, crate::theme::MAX_UI_FONT_SIZE);
        assert_eq!(
            ctx.global_style().text_styles[&egui::TextStyle::Body].size,
            crate::theme::MAX_UI_FONT_SIZE
        );
        assert_eq!(
            ctx.global_style().text_styles[&egui::TextStyle::Heading].size,
            21. * 1.25
        );
    }

    fn test_art<'a>(
        textures: &'a std::collections::HashMap<&'static str, egui::TextureHandle>,
    ) -> Art<'a> {
        Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::theme::Palette::new(false),
            textures,
        }
    }

    fn painted_text(out: &egui::FullOutput) -> String {
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn find_label(out: &egui::FullOutput, label: &str) -> Vec<egui::Rect> {
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn new_node_dialog_requires_fields_and_templates_fill_only_the_prompt() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = test_art(&textures);
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 1300.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.session_dialog(ui, &art),
            );
            out.textures_delta.clear();
            out
        };
        let click = |app: &mut Harness, pos: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
            frame(app, vec![press(false)]);
        };

        // egui animates modals in; positions move during the first frames, so
        // settle the layout before clicking any label.
        let settle = |app: &mut Harness| {
            for _ in 0..24 {
                frame(app, vec![]);
            }
        };
        app.open_new_node(1);
        settle(&mut app);
        let out = frame(&mut app, vec![]);
        let repo = find_label(&out, "Repo Node");
        assert_eq!(repo.len(), 1, "built-in template is offered");
        click(&mut app, repo[0].center());
        settle(&mut app);
        let draft = match &mut app.controls.dialog {
            Some(Dialog::NewNode(draft)) => draft,
            _ => panic!("node dialog stays open"),
        };
        assert!(draft.prompt.contains("Git 仓库节点"));
        assert!(draft.repo, "the Repo Node template suggests a repo node");
        assert!(draft.title.is_empty() && draft.folder.is_empty());

        let out = frame(&mut app, vec![]);
        let create = find_label(&out, "创建节点");
        assert_eq!(create.len(), 1);
        click(&mut app, create[0].center());
        settle(&mut app);
        let draft = match &mut app.controls.dialog {
            Some(Dialog::NewNode(draft)) => draft,
            _ => panic!("required fields keep the dialog open"),
        };
        assert_eq!(draft.error.as_deref(), Some("请填写节点名"));
        draft.title = "Core".into();
        draft.folder = "crates/core".into();
        settle(&mut app);
        let out = frame(&mut app, vec![]);
        let create = find_label(&out, "创建节点");
        click(&mut app, create[0].center());
        settle(&mut app);
        assert!(app.controls.dialog.is_none());
        let node = &app.book.workspaces[1].nodes[0];
        assert_eq!(node.title, "Core");
        assert_eq!(node.folder, "crates/core");
        assert!(node.repo);
        assert!(node.prompt.contains("Git 仓库节点"));

        // Template CRUD lives in the same dialog and is persisted with the book.
        app.open_new_node(1);
        if let Some(Dialog::NewNode(draft)) = &mut app.controls.dialog {
            draft.template_name = "Review".into();
            draft.template_prompt = "audit changes".into();
        }
        settle(&mut app);
        let out = frame(&mut app, vec![]);
        let adds = find_label(&out, "新增模板");
        assert_eq!(adds.len(), 1, "the add-template button is visible");
        click(&mut app, adds[0].center());
        settle(&mut app);
        assert_eq!(app.book.node_templates.len(), 1);
        assert_eq!(app.book.node_templates[0].name, "Review");
        settle(&mut app);
        let out = frame(&mut app, vec![]);
        let remove = find_label(&out, "删除模板");
        assert_eq!(remove.len(), 1);
        click(&mut app, remove[0].center());
        assert!(app.book.node_templates.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn node_rows_group_sessions_and_collapse_independently() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = test_art(&textures);
        let node = app
            .book
            .add_node(1, "Core", "crates/core", "node prompt", true)
            .unwrap();
        let id = app.book.reserve(&mut *app.store).unwrap();
        app.book
            .create(1, Some(node), "Node session".into(), id, None);
        app.conversations.push(Conversation::default());
        let id = app.book.reserve(&mut *app.store).unwrap();
        app.book.create(1, None, "Direct session".into(), id, None);
        app.conversations.push(Conversation::default());
        let bounds =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(crate::SIDEBAR_WIDTH, 900.));
        let frame = |app: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| app.sidebar(ui, &art),
            );
            out.textures_delta.clear();
            out
        };
        let out = frame(&mut app, vec![]);
        let text = painted_text(&out);
        assert!(text.contains("Core · crates/core"), "{text}");
        assert!(text.contains("Node session"), "{text}");
        assert!(text.contains("Direct session"), "{text}");
        let node_title = find_label(&out, "Core · crates/core");
        let pos = node_title[0].center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(&mut app, vec![press(false)]);
        assert!(app.controls.collapsed_nodes.contains(&node));
        let text = painted_text(&frame(&mut app, vec![]));
        assert!(!text.contains("Node session"), "{text}");
        assert!(text.contains("Direct session"), "{text}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn repo_nodes_alone_expose_diff_branch_and_merge() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = test_art(&textures);
        let repo = app.book.add_node(1, "Repo", "repo", "p", true).unwrap();
        let plain = app.book.add_node(1, "Plain", "plain", "p", false).unwrap();
        let mut session = |workspace, node, title: &str| {
            let id = app.book.reserve(&mut *app.store).unwrap();
            let index = app.book.create(workspace, node, title.into(), id, None);
            app.conversations.push(Conversation::default());
            index
        };
        let repo_session = session(1, Some(repo), "repo session");
        let plain_session = session(1, Some(plain), "plain session");
        let direct_session = session(1, None, "direct session");
        let chat_session = session(CHAT_CONTAINER, None, "chat session");

        for (index, is_repo) in [
            (repo_session, true),
            (plain_session, false),
            (direct_session, false),
            (chat_session, false),
        ] {
            app.selected = index;
            app.pending_view = None;
            app.request_view(crate::panes::PaneContent::Diff);
            assert_eq!(app.pending_view.is_some(), is_repo);
            if !is_repo {
                assert!(
                    matches!(&app.status, Notice::Text(text) if text.contains("Diff 视图仅用于 Git 仓库节点"))
                );
            }

            app.open_pick_view(crate::panes::Direction::Right);
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.));
            let render_picker = |app: &mut Harness| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(bounds),
                        ..Default::default()
                    },
                    |ui| app.session_dialog(ui, &art),
                );
                out.textures_delta.clear();
                out
            };
            render_picker(&mut app);
            let picker = painted_text(&render_picker(&mut app));
            assert_eq!(picker.contains("Diff 视图"), is_repo, "{picker}");
            app.controls.dialog = None;

            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 2400.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    app.session_manage(ui, 1.);
                },
            );
            out.textures_delta.clear();
            let manage = painted_text(&out);
            assert_eq!(manage.contains("从当前历史分叉"), is_repo, "{manage}");
            let workspace_session = index != chat_session;
            assert_eq!(
                manage.contains("当前工作区规则与索引"),
                workspace_session,
                "{manage}"
            );
        }

        // The merge control exists only for a repository session that owns a
        // worktree, and never for a plain node or Chat.
        let tree: crate::session_worktree::Worktree = serde_json::from_value(serde_json::json!({
            "path": "/tmp/ziel-test-tree",
            "branch": "ziel/test-tree",
            "id": 99,
            "root": "/tmp/ziel-test-repo",
            "destination_ref": "refs/heads/main",
            "registration": "registration"
        }))
        .unwrap();
        app.book.sessions[repo_session].worktree = Some(tree.clone());
        app.selected = repo_session;
        assert!(
            app.composer_input_buttons()
                .iter()
                .any(|button| button.id == "merge-worktree")
        );
        app.book.sessions[plain_session].worktree = Some(tree);
        app.selected = plain_session;
        assert!(
            !app.composer_input_buttons()
                .iter()
                .any(|button| button.id == "merge-worktree")
        );
        app.selected = chat_session;
        assert!(
            !app.composer_input_buttons()
                .iter()
                .any(|button| button.id == "merge-worktree")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn startup_applies_existing_toml_and_generates_a_mirror_when_missing() {
        let ctx = egui::Context::default();
        let mut io = crate::config_file::ConfigIo::memory_watchable();
        io.write("version = 1\n[ui]\nlanguage = \"En\"\nfont_size = 19.0\n")
            .unwrap();
        let app = Harness::with_store(&ctx, Ok(session_store::memory()), io);
        assert_eq!(app.book.language, Lang::En);
        assert_eq!(app.book.font_size, 19.);
        assert!(app.controls.config.error.is_none());
        assert!(app.controls.config.applied.contains("language = \"En\""));

        let app = Harness::with_store(
            &ctx,
            Ok(session_store::memory()),
            crate::config_file::ConfigIo::memory_watchable(),
        );
        let generated = app.controls.config.io.read().unwrap().unwrap();
        assert!(generated.contains("version = 1"));
        assert!(generated.contains("[ui]"));
        assert!(!generated.contains("[[workspaces]]\n\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn config_editor_saves_only_valid_toml_and_keeps_previous_values_on_error() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let mut document = crate::config_doc::Document::from_book(&app.book);
        document.ui.font_size = 19.;
        document.ui.theme = crate::theme::ThemeKind::DefaultDark;
        let text = document.to_toml().unwrap();
        app.controls.config.editor = text.clone();
        app.save_config_from_editor(&ctx);
        assert_eq!(app.book.font_size, 19.);
        assert_eq!(app.theme_kind, crate::theme::ThemeKind::DefaultDark);
        let body = ctx
            .style_of(egui::Theme::Dark)
            .text_styles
            .get(&egui::TextStyle::Body)
            .map_or(0., |font| font.size);
        let expected = crate::theme::Typography::default().body * crate::theme::ui_font_scale(19.);
        assert!(
            (body - expected).abs() < 0.01,
            "config save must apply the global body size: {body} vs {expected}"
        );
        assert!(app.controls.config.error.is_none());
        assert_eq!(
            app.controls.config.io.read().unwrap().as_deref(),
            Some(text.as_str())
        );

        app.controls.config.editor = "version = 1\n[ui]\nfont_size = \"bad\"\n".into();
        app.save_config_from_editor(&ctx);
        assert_eq!(app.book.font_size, 19.);
        assert_eq!(
            app.controls.config.io.read().unwrap().as_deref(),
            Some(text.as_str())
        );
        assert!(app.controls.config.error.is_some());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn config_ai_output_waits_in_the_editor_until_explicit_save() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let original = app.book.font_size;
        let base = crate::config_doc::Document::from_book(&app.book)
            .to_toml()
            .unwrap();
        let proposed = base.replace("font_size = 16.0", "font_size = 19.0");
        assert_ne!(
            base, proposed,
            "the generated document must expose font_size"
        );
        app.controls.config.ai = Some(crate::config_ui::Assistant::finished_for_test(
            &proposed,
            &app.controls.config.editor,
            &base,
        ));
        app.controls.config.last_poll = -1.;
        app.poll_config(&ctx);
        assert_eq!(
            app.book.font_size, original,
            "AI output must not be applied before an explicit save"
        );
        assert_eq!(app.controls.config.editor, proposed.trim());
        assert!(app.controls.config.dirty());
        assert!(app.controls.config.ai.as_ref().unwrap().handled);

        app.save_config_from_editor(&ctx);
        assert_eq!(app.book.font_size, 19.);
        assert!(app.controls.config.ai.is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stale_or_invalid_ai_proposals_cannot_overwrite_newer_edits() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let book = Document::from_book(&app.book).to_toml().unwrap();
        let baseline = app.controls.config.editor.clone();
        let mut proposal = app.controls.config.editor.clone();
        proposal.push_str("\n# AI draft");
        app.controls.config.ai = Some(config_ui::Assistant::finished_for_test(
            &proposal, &baseline, &book,
        ));
        app.controls.config.editor.push_str("\n# newer user edit");
        let draft = app.controls.config.editor.clone();
        app.poll_config_ai(&ctx);
        assert_eq!(app.controls.config.editor, draft);
        assert_eq!(
            app.controls.config.error.as_deref(),
            Some(i18n::t(app.book.language, Key::ConfigProposalStale))
        );
        app.controls.config.ai = Some(config_ui::Assistant::finished_for_test(
            "not toml", &draft, &book,
        ));
        app.poll_config_ai(&ctx);
        assert_eq!(app.controls.config.editor, draft);
        assert!(app.controls.config.ai.as_ref().unwrap().error.is_some());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn external_config_changes_hot_reload_but_never_overwrite_a_dirty_editor() {
        let ctx = egui::Context::default();
        let mut app = Harness::with_store(
            &ctx,
            Ok(session_store::memory()),
            crate::config_file::ConfigIo::memory_watchable(),
        );
        let mut document = crate::config_doc::Document::from_book(&app.book);
        document.ui.font_size = 19.;
        let text = document.to_toml().unwrap();
        app.controls.config.io.write(&text).unwrap();
        app.controls.config.last_poll = -1.;
        app.poll_config(&ctx);
        assert_eq!(app.book.font_size, 19.);
        assert_eq!(app.controls.config.editor, text);
        assert!(app.controls.config.error.is_none());

        let applied = app.controls.config.applied.clone();
        app.controls
            .config
            .io
            .write("version = 1\n[ui]\nfont_size = \"bad\"\n")
            .unwrap();
        app.controls.config.last_poll = -1.;
        app.poll_config(&ctx);
        assert_eq!(app.book.font_size, 19.);
        assert!(app.controls.config.error.is_some());
        assert_ne!(app.controls.config.editor, applied);

        app.controls.config.editor = "my unsaved draft".into();
        let mut document = crate::config_doc::Document::from_book(&app.book);
        document.ui.font_size = 18.;
        let external = document.to_toml().unwrap();
        app.controls.config.io.write(&external).unwrap();
        app.controls.config.last_poll = -1.;
        app.poll_config(&ctx);
        assert_eq!(app.book.font_size, 19., "dirty edits block hot reload");
        assert_eq!(
            app.controls.config.pending_external.as_deref(),
            Some(external.as_str())
        );
        assert!(
            !app.controls
                .config
                .notice
                .as_deref()
                .unwrap_or_default()
                .is_empty()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn config_tab_renders_the_editor_path_and_ai_assistant() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = test_art(&textures);
        app.controls.show_more = true;
        app.controls.tab = Tab::Config;
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100., 1400.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        output.textures_delta.clear();
        let text = painted_text(&output);
        for label in [
            "配置文件",
            "编辑配置",
            "保存并应用",
            "AI 配置助手",
            "请 AI 修改",
        ] {
            assert!(text.contains(label), "missing {label}: {text}");
        }
        assert!(app.controls.config.editor.contains("version = 1"));
    }
}
