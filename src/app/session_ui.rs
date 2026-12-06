//! Navigation and platform coordination. Session history and policy live in `sessions`.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::PathBuf,
    sync::mpsc,
};

use eframe::egui;

#[cfg(test)]
use crate::{ANSWER, CHAT_NAMES, Pair, QUESTION};
use crate::{
    Art, Conversation, Harness, LlmConnection, Notice, Outcome, TaskStatus, VoiceInput,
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

/// A session store that opened but whose metadata failed validation. Keeping
/// the handle lets the user delete the offending files from the storage
/// notification without a second open (and without racing another instance).
pub(crate) struct StorageRecovery {
    pub(crate) store: Box<dyn SessionStore>,
}

mod commands;
mod dialogs;
mod settings;
#[cfg(test)]
mod tests;
mod workspace;

pub(crate) fn restore(
    storage: Result<Box<dyn SessionStore>, String>,
    config_io: ConfigIo,
) -> (
    Book,
    Box<dyn SessionStore>,
    Notice,
    bool,
    ConfigState,
    Option<StorageRecovery>,
) {
    /// Test fixtures keep the old demo chats so layout tests stay independent
    /// of a real profile. Release builds seed one empty Chat session.
    fn seed(store: &mut dyn SessionStore) -> Result<(Book, bool), String> {
        #[cfg(test)]
        {
            let book = Book::demo(&CHAT_NAMES);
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
            Ok((book, true))
        }
        #[cfg(not(test))]
        {
            let book = Book::new();
            book.save(store)?;
            Ok((book, false))
        }
    }
    fn fallback() -> Book {
        #[cfg(test)]
        {
            Book::demo(&CHAT_NAMES)
        }
        #[cfg(not(test))]
        {
            Book::new()
        }
    }
    let (mut book, mut store, mut status, demo, recovery) = match storage {
        Ok(mut store) => match Book::load(&*store) {
            Ok(Some(book)) => (book, store, Notice::Text("".into()), false, None),
            Ok(None) => match seed(&mut *store) {
                Ok((book, demo)) => (book, store, Notice::Text("".into()), demo, None),
                Err(error) => {
                    let mut memory = session_store::memory();
                    let book = seed(&mut *memory).map_or_else(|_| fallback(), |row| row.0);
                    (
                        book,
                        memory,
                        Notice::StorageUnavailable(
                            format!("存储不可用：本次仅保存在内存中。{error}").into(),
                        ),
                        cfg!(test),
                        Some(StorageRecovery { store }),
                    )
                }
            },
            Err(error) => {
                let mut memory = session_store::memory();
                let book = seed(&mut *memory).map_or_else(|_| fallback(), |row| row.0);
                (
                    book,
                    memory,
                    Notice::StorageUnavailable(
                        format!("存储不可用：本次仅保存在内存中。{error}").into(),
                    ),
                    cfg!(test),
                    Some(StorageRecovery { store }),
                )
            }
        },
        Err(error) => {
            let mut memory = session_store::memory();
            let book = seed(&mut *memory).map_or_else(|_| fallback(), |row| row.0);
            (
                book,
                memory,
                Notice::StorageUnavailable(
                    format!("存储不可用：本次仅保存在内存中。{error}").into(),
                ),
                cfg!(test),
                None,
            )
        }
    };
    let config = bootstrap_config(&mut book, &mut *store, config_io);
    if config.error.is_some() && matches!(&status, Notice::Text(text) if text.is_empty()) {
        status = Notice::Error(config.error.clone().unwrap_or_default().into());
    }
    (book, store, status, demo, config, recovery)
}

/// Applies the TOML document before the first UI frame, or creates it from the
/// loaded book. A parse/validation error keeps the JSON-backed settings and
/// exposes the rejected text in the editor for repair.
fn bootstrap_config(
    book: &mut Book,
    store: &mut dyn SessionStore,
    mut io: ConfigIo,
) -> ConfigState {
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
                // Legacy files contain plaintext keys. Rewrite once with
                // keyring/memory references, leaving comments behind only for
                // this explicit migration.
                let editor = if crate::secrets::contains_inline_secret(&text) {
                    match Document::from_book(book).to_toml() {
                        Ok(serialized) => {
                            if let Err(error) = io.write(&serialized) {
                                let mut state = ConfigState::new(io, text);
                                state.error = Some(error);
                                return state;
                            }
                            serialized
                        }
                        Err(error) => {
                            let mut state = ConfigState::new(io, text);
                            state.error = Some(error);
                            return state;
                        }
                    }
                } else {
                    text
                };
                let mut state = ConfigState::new(io, editor);
                state.notice = Some(i18n::t(language, Key::ConfigLoaded).into());
                state
            }
            Err(error) => {
                let mut state = ConfigState::new(io, fallback);
                state.editor = text.clone();
                state.observed = text;
                state.error = Some(error);
                let _ = book.save(store);
                state
            }
        },
        Ok(None) => {
            let mut state = ConfigState::new(io, fallback.clone());
            match state.io.write(&fallback) {
                Ok(()) => {
                    let _ = book.save(store);
                    match state.io.warning() {
                        Some(reason) => {
                            state.error = Some(reason.to_owned());
                        }
                        None => {
                            state.notice = Some(i18n::t(language, Key::ConfigGenerated).into());
                        }
                    }
                }
                Err(error) => state.error = Some(error),
            }
            state
        }
        Err(error) => {
            let mut state = ConfigState::new(io, fallback);
            state.error = Some(error);
            let _ = book.save(store);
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
    Mcp,
    Desktop,
    FileTree,
    Archive,
    Shortcuts,
    Prompts,
    Skills,
    Orchestration,
    Config,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveDeleteTarget {
    Workspace(usize),
    Node { workspace: usize, node: u64 },
    Session(usize),
}

pub(crate) enum Dialog {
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
    /// Confirmation opened from the storage-unavailable toast. Deleting the
    /// invalid metadata and its transcripts is permanent.
    StorageReset,
    PickView {
        direction: crate::panes::Direction,
    },
}

#[derive(Clone)]
pub(crate) enum DialogAction {
    Confirm,
    CreateWithWorktree,
    DeleteStorage,
    Cancel,
    Pick(crate::panes::PaneContent),
}

/// Draft for the New Node dialog. The template editor is kept in the same draft
/// so adding or deleting a preset never closes the modal or loses typed fields.
pub(crate) struct NodeDraft {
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
pub(crate) struct Pending {
    pub(crate) question: String,
    /// Absolute reply index on the job's thread, independent of paging and focus.
    regenerates: Option<usize>,
    /// Names copied from the draft at send time so the pending bubble shows the
    /// same attachment line that will be written to the transcript.
    pub(crate) attachments: Vec<String>,
    /// Full contents kept for the duration of the request so a provider failure
    /// or a stop can put the files back into the composer without re-reading.
    pub(crate) files: Vec<Attachment>,
    /// Web results reported by the search tool just before the terminal event.
    pub(crate) sources: Vec<SourceRef>,
    /// Fallback/parsing notices collected while the reply streams. Persisted
    /// next to the finished answer.
    pub(crate) notices: Vec<ReplyNotice>,
    pub(crate) progress: String,
    reasoning: Option<crate::reasoning::Update>,
}

impl Pending {
    pub(crate) fn view(&self) -> crate::conversation::PendingView<'_> {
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
pub(crate) enum GitResult {
    Created {
        workspace: usize,
        node: Option<u64>,
        title: String,
        id: u64,
        tree: session_worktree::Worktree,
    },
    Merged,
}

pub(crate) type WebTestOutcome = Result<Vec<crate::websearch::WebResult>, String>;
pub(crate) type WebTestReceiver = mpsc::Receiver<WebTestOutcome>;
pub(crate) type VoiceTestOutcome = Result<String, voice::TranscriptionError>;
pub(crate) type VoiceTestReceiver = mpsc::Receiver<VoiceTestOutcome>;

pub(crate) struct SessionControls {
    pub show_more: bool,
    tab: Tab,
    pub(crate) dialog: Option<Dialog>,

    pub(crate) jobs: Jobs,
    pub(crate) pending: HashMap<u64, Pending>,
    /// Unsent outboxes, scoped to branches and never written to SessionStore.
    pub(crate) queues: HashMap<u64, Queue>,
    /// Editable TOML configuration mirror. Its editor buffer is independent of
    /// the last applied document so external hot reload cannot discard drafts.
    pub(crate) config: ConfigState,
    drafts: HashMap<u64, String>,
    parked: HashMap<u64, Conversation>,
    pub(crate) catalog: Vec<ModelDescriptor>,

    discoveries: HashMap<String, mpsc::Receiver<Discovery>>,
    collapsed_workspaces: HashSet<usize>,
    /// Node rows are expanded by default; only explicitly collapsed ids are stored.
    collapsed_nodes: HashSet<u64>,
    branch_name: String,
    delegation: String,
    peer: Option<usize>,
    peer_message: String,
    /// Draft for the selected session's goal. Kept out of the book until the
    /// user commits it, so typing does not rewrite metadata every frame.
    goal_session: Option<usize>,
    goal_draft: String,
    /// Session whose command rules are being edited, plus the unsaved text.
    policy_session: Option<usize>,
    policy_rules: String,
    /// Unsaved stdio argument buffers, keyed by MCP server id.
    pub(crate) mcp_args: HashMap<u64, String>,
    /// Skills explicitly selected for the next send, keyed by branch thread.
    pub(crate) selected_skills: HashMap<u64, Vec<String>>,
    /// Inline `/` picker state; recomputed from the draft each frame.
    pub(crate) slash: Option<crate::app::slash::State>,
    memory_pages: HashMap<usize, usize>,
    code_theme_dirty: bool,
    pub(crate) workspace_context: HashMap<PathBuf, WorkspaceContext>,
    /// Full directory tree for the Files view, scanned once per workspace
    /// root. Kept separate from `workspace_context`, which is a bounded AI
    /// prompt preview and must not drive the visible tree.
    pub(crate) file_trees: HashMap<PathBuf, Result<crate::file_tree::FileNode, String>>,
    /// Openness of every folder in the Files view, keyed by `(root thread id,
    /// pane tab id)`. Each Files tab (in any view, in any pane) has its own
    /// state; keeping it here instead of egui's persisted widget state lets the
    /// 「全部展开」/「全部折叠」 buttons and the default-expansion setting drive it.
    pub(crate) file_tree_states: HashMap<(u64, u64), egui_ltreeview::TreeViewState<String>>,
    /// Derived Git snapshots and in-flight code reviews, keyed by session root.
    /// This is view state: it is never written to metadata, TOML or layouts.
    pub(crate) diff: crate::app::diff_view::DiffCache,
    /// Native command approvals. The worker owns the response sender; the UI
    /// holds the request until the user decides.
    pub(crate) approval_rx: Option<mpsc::Receiver<crate::capabilities::policy::ApprovalRequest>>,
    pub(crate) approval: Option<crate::capabilities::policy::ApprovalRequest>,
    /// One in-flight web-provider test call. Polled by the settings page; the
    /// provider id keys the result shown under its row.
    pub(crate) web_test: Option<(u64, WebTestReceiver)>,
    /// Last finished test outcome, shown under the matching provider row.
    pub(crate) web_test_result: Option<(u64, WebTestOutcome)>,
    /// Target page for fetch-provider tests. The provider endpoint is the API
    /// address (for example `api.tavily.com/extract`), never the page to
    /// extract, so tests need a separate URL. Only a probe: live calls still
    /// receive their real target through `ctx.url`.
    pub(crate) web_test_url: String,
    /// One in-flight speech-provider test. The sample is a short silent WAV, so
    /// it verifies transport/auth without opening the microphone.
    pub(crate) voice_test: Option<(u64, VoiceTestReceiver)>,
    pub(crate) voice_test_result: Option<(u64, VoiceTestOutcome)>,
    /// Files waiting for the next send, keyed by thread so switching sessions
    /// preserves each composer's attachments. Contents stay in memory only.
    pub(crate) attachments: HashMap<u64, Vec<Attachment>>,
    /// One in-flight platform picker. The id is the thread active when the
    /// picker opened, not whichever session is selected when it finishes.
    pub(crate) attach_pick: Option<(u64, mpsc::Receiver<attachments::PickOutcome>)>,
    /// Files being imported as local skills from the Skills settings page.
    pub(crate) skill_pick: Option<mpsc::Receiver<attachments::PickOutcome>>,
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
            goal_session: None,
            goal_draft: String::new(),
            policy_session: None,
            policy_rules: String::new(),
            mcp_args: HashMap::new(),
            selected_skills: HashMap::new(),
            slash: None,
            memory_pages: HashMap::new(),
            code_theme_dirty: false,
            workspace_context: HashMap::new(),
            file_trees: HashMap::new(),
            file_tree_states: HashMap::new(),
            diff: HashMap::new(),
            approval_rx: None,
            approval: None,
            web_test: None,
            web_test_result: None,
            web_test_url: "https://example.com/".into(),
            voice_test: None,
            voice_test_result: None,
            attachments: HashMap::new(),
            attach_pick: None,
            skill_pick: None,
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
    pub(crate) fn for_book(book: &Book) -> Self {
        Self {
            catalog: book.configured_models(),
            ..Self::default()
        }
    }

    /// Switches “More” straight to the shortcut editor, used by F1 and the Help action.
    pub(crate) fn open_shortcuts(&mut self) {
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
