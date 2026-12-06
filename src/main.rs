mod agent;
mod app;
mod capabilities;

pub(crate) use agent::{ai_config, desktop, runtime as agent_runtime, skills};
pub(crate) use app::files::{
    expose_file_tree_rows, is_markdown, read_markdown, set_all_open, show_file_tree,
};
pub(crate) use app::header::{
    dock_style, paint_header_marks, pane_content_title, split_toolbar_bounds,
};
pub(crate) use app::menus::{image_link, screenshot_label, share_menu};
pub(crate) use app::rows::{
    archive_drag_start, archive_row_painter, archive_slots, node_row, sidebar_header,
    workspace_session_row,
};
pub(crate) use app::session_ui;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use app::window::resize_window;
pub(crate) use app::window::{paint_edge_gradient, paint_focus_glow};
pub(crate) use chat::{conversation, pair_export};
pub(crate) use config::{doc as config_doc, file as config_file, ui as config_ui};
#[cfg(target_arch = "wasm32")]
pub(crate) use dock::web;
pub(crate) use dock::{file_tree, layout, pane_control, panes, terminal};
pub(crate) use integrations::adapter::{editor as adapter_editor, ui as adapter_ui};
pub(crate) use integrations::{
    adapter, attachment_flow, attachments, documents, mcp, vision, voice, websearch,
};
pub(crate) use provider::{files as provider_files, transport as provider_transport};
pub(crate) use render::{code_block, editor, markdown, math, mermaid};
pub(crate) use sessions::{
    export as session_export, jobs as session_jobs, message_queue, prompts, reasoning, reply_meta,
    status as session_status, store as session_store, worktree as session_worktree,
};
#[cfg(target_arch = "wasm32")]
pub(crate) use ui::a11y_web;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use ui::window_controls;
pub(crate) use ui::{
    a11y, clipboard, i18n, icons, image_output, keymap, marker_rail, queue_ui, sidebar_motion,
    text_overlay, theme, widgets,
};
pub(crate) use workspace::{context as workspace_context, tools as workspace_tools};
mod chat;
mod config;
mod dock;
mod integrations;
mod provider;
mod render;
mod secrets;

mod sessions;
mod ui;
mod workspace;

use std::path::PathBuf;

#[cfg(test)]
use ai_config::AiConfig;
use conversation::{Conversation, Pair, PairAction};
use egui_commonmark::CommonMarkCache;
use egui_dock::widgets::tab_viewer::OnCloseResponse;
use egui_dock::{AllowedSplits, DockArea, Style as DockStyle, TabViewer};
use egui_ltreeview::{Action as TreeAction, NodeBuilder, TreeView};
use i18n::Key;
use keymap::Action as Shortcut;
use panes::{Direction, Pane, PaneContent, PaneTree};
use session_status::{LlmConnection, Outcome, TaskStatus};
use session_store::SessionStore;
use session_ui::{Dialog, SessionControls};
use sessions::{Book, CHAT_CONTAINER};
use sidebar_motion::SidebarMotion;

use std::{
    borrow::Cow,
    collections::HashMap,
    io,
    path::Path,
    sync::{Arc, mpsc},
};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetText,
};

#[cfg(not(target_arch = "wasm32"))]
const SIZE: [f32; 2] = [1299.0, 869.0];
#[cfg(test)]
const QUESTION: &str = "为什么我....";
#[cfg(test)]
const ANSWER: &str = "你看到的 Increased Range 和 Freeze 这两个词，不是 GTNH 匠魂弩的强化——它们是另一种东西：Enhanced Ender Pearl（强化末影珍珠）的词缀效果。";
#[cfg(test)]
const CHAT_NAMES: [&str; 4] = [
    "Questions About Code",
    "Education",
    "Painting House",
    "如何打开电脑麦克风",
];
#[cfg(test)]
const DEMO_CHAT_TASKS: [TaskStatus; CHAT_NAMES.len()] = [
    TaskStatus::Completed {
        outcome: Outcome::Success,
        seen: true,
    },
    TaskStatus::Completed {
        outcome: Outcome::Success,
        seen: false,
    },
    TaskStatus::Completed {
        outcome: Outcome::Failure,
        seen: true,
    },
    TaskStatus::Working,
];

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_min_inner_size([650.0, 435.0])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "Ziel",
        options,
        Box::new(|cc| Ok(Box::new(Harness::open(&cc.egui_ctx)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::launch();
}

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Tektur".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/Tektur.ttf"
        ))),
    );
    let family = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    family.insert(0, "Tektur".into());
    #[cfg(not(target_arch = "wasm32"))]
    let yahei = std::env::var_os("ZIEL_YAHEI_FONT")
        .map(|path| (PathBuf::from(path), 0))
        .or_else(system_chinese_font);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((path, index)) = yahei.filter(|(path, _)| path.is_file())
        && let Ok(bytes) = std::fs::read(path)
    {
        fonts.font_data.insert(
            "Chinese".into(),
            Arc::new(egui::FontData {
                index,
                ..egui::FontData::from_owned(bytes)
            }),
        );
        family.insert(1, "Chinese".into());
    }
    fonts
}

#[cfg(not(target_arch = "wasm32"))]
fn system_chinese_font() -> Option<(PathBuf, u32)> {
    #[cfg(target_os = "windows")]
    {
        let path = PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts/msyh.ttc");
        return Some((path, 0));
    }
    #[cfg(not(target_os = "windows"))]
    for (pattern, family) in [
        ("Microsoft YaHei", "Microsoft YaHei"),
        ("Noto Sans CJK SC", "Noto Sans CJK SC"),
    ] {
        let output = std::process::Command::new("fc-match")
            .args(["-f", "%{family}\n%{file}\n%{index}", pattern])
            .output()
            .ok()?;
        let value = String::from_utf8_lossy(&output.stdout);
        let mut lines = value.lines();
        if lines
            .next()?
            .split(',')
            .any(|name| name.eq_ignore_ascii_case(family))
        {
            return Some((
                PathBuf::from(lines.next()?),
                lines.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            ));
        }
    }
    #[cfg(not(target_os = "windows"))]
    None
}

pub(crate) use theme::Palette;
#[cfg(test)]
pub(crate) use theme::app_visuals;

/// Comfortable type and spacing for default-styled surfaces (more view, dialogs,
/// popup lists) so they read at the app's scale instead of egui's cramped defaults.
fn roomy_style(style: &mut egui::Style, scale: f32) {
    style.spacing.item_spacing = egui::vec2(10., 9.) * scale;
    style.spacing.button_padding = egui::vec2(12., 7.) * scale;
    style.spacing.indent = 20. * scale;
    style.spacing.extra_text_line_spacing = 4. * scale;
    // Text sizes follow the app-wide UI font setting, never the window scale.
    // The style we inherited carries that setting in its Body size.
    let font_scale = theme::font_scale_from_style(style);
    theme::text_styles(style, font_scale);
    theme::quiet_debug_overlays(style);
}

fn show_menu<R>(
    response: &egui::Response,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    styled_menu(egui::Popup::menu(response), scale, add_contents)
}

fn show_context_menu<R>(
    response: &egui::Response,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    styled_context_menu(response, false, scale, add_contents)
}

/// Like [`show_context_menu`], but `force_open` opens it on a frame where the
/// response itself did not observe the secondary click (the tree node owns it).
fn styled_context_menu<R>(
    response: &egui::Response,
    force_open: bool,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let popup = egui::Popup::context_menu(response);
    let popup = if force_open {
        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        popup
    };
    styled_menu(popup, scale, add_contents)
}

fn styled_menu<R>(
    popup: egui::Popup,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    popup
        .style(egui::style::StyleModifier::new(move |style| {
            roomy_style(style, scale);
            style.spacing.button_padding = egui::vec2(10., 6.) * scale;
            style.spacing.item_spacing.y = 4. * scale;
        }))
        .show(|ui| {
            let result = ui.scope(add_contents);
            if let Some(pointer) = result.response.hover_pos() {
                let row_height = ui.text_style_height(&egui::TextStyle::Button)
                    + ui.spacing().extra_text_line_spacing
                    + ui.spacing().button_padding.y * 2.
                    + ui.spacing().item_spacing.y;
                let content = result.response.rect;
                let index = ((pointer.y - content.top()) / row_height).floor();
                let row = Rect::from_min_size(
                    Pos2::new(content.left(), content.top() + index * row_height),
                    Vec2::new(content.width(), row_height),
                )
                .intersect(content)
                .shrink(1.);
                if row.height() > 4. {
                    ui.painter().rect_stroke(
                        row,
                        5,
                        Stroke::new(2., ui.visuals().text_color()),
                        StrokeKind::Inside,
                    );
                }
            }
            result.inner
        })
}

struct Art<'a> {
    origin: Pos2,
    scale: f32,
    /// User-configurable UI font multiplier. Kept separate from `scale` so
    /// resizing the window never changes text size.
    font_scale: f32,
    colors: Palette,
    textures: &'a HashMap<&'static str, egui::TextureHandle>,
}

type Bounds = [f32; 4];
const ICON_GLYPH_RATIO: f32 = 0.75;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Time,
    Status,
    Language,
}

const SIDEBAR_WIDTH: f32 = 282.;
const SIDEBAR_TRIGGER: i8 = 8;
const SIDEBAR_SHADOW: f32 = 24.;
const SIDEBAR_ROW_LEADING_CENTER: f32 = 19.;
/// Height of the global header (window controls, split toolbar) above the dock.
const HEADER: f32 = 42.;

#[derive(Clone, Copy)]
struct WindowLayout {
    size: Vec2,
    left: f32,
    chat_right: f32,
    /// Logical top of the pane body. `0` for the full window; a split pane below the top
    /// passes its own body top so the chat does not paint into the pane above it.
    top: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComposerAction {
    Share,
    Screenshot,
    Mute,
    Mic,
    Send,
    Attach,
    AiConfig,
    Manage,
    Summary,
    Merge,
}

/// One interactive voice-input attempt. The target thread is fixed when the
/// microphone starts, so a transcript still reaches the right composer after a
/// session switch. `Stopping` and `Transcribing` are distinct because the
/// browser finishes recording asynchronously before the HTTP request starts.
enum VoiceInput {
    Idle,
    Starting {
        thread: u64,
        recording: voice::Recording,
    },
    Recording {
        thread: u64,
        recording: voice::Recording,
    },
    Stopping {
        thread: u64,
        receiver: mpsc::Receiver<Result<voice::AudioClip, String>>,
    },
    Transcribing {
        thread: u64,
        receiver: mpsc::Receiver<Result<String, voice::TranscriptionError>>,
    },
}

#[derive(Clone, Copy)]
struct ComposerButton {
    id: &'static str,
    icon: &'static str,
    tip: &'static str,
    action: ComposerAction,
}

#[derive(Clone, Copy)]
struct ComposerRail {
    height: f32,
    width: f32,
    align_right: bool,
}

/// Number of buttons that fit on the vertical main axis.
fn flex_rows(height: f32, button: f32, spacing: f32) -> usize {
    (((height + spacing) / (button + spacing)).floor() as usize).max(1)
}

/// Cross-axis columns needed for `count` buttons when wrapping column-first.
fn flex_columns(count: usize, rows: usize) -> usize {
    if count == 0 {
        1
    } else {
        count.div_ceil(rows.max(1)).max(1)
    }
}

fn flex_rail_width(columns: usize, button: f32, spacing: f32) -> f32 {
    let columns = columns.max(1) as f32;
    columns * button + (columns - 1.) * spacing
}

fn sidebar_trigger_rect(viewport: Rect) -> Rect {
    Rect::from_min_size(
        viewport.min,
        Vec2::new(
            f32::from(SIDEBAR_TRIGGER).min(viewport.width()),
            viewport.height(),
        ),
    )
}

fn sidebar_hover_target(viewport: Rect, visible: Rect, pointer: Option<Pos2>) -> bool {
    pointer.is_some_and(|p| {
        let trigger = sidebar_trigger_rect(viewport);
        viewport.contains(p) && (p.x < trigger.right() || visible.contains(p))
    })
}

fn chat_margin(inset: i8) -> egui::Margin {
    egui::Margin {
        left: inset + SIDEBAR_TRIGGER,
        ..egui::Margin::same(inset)
    }
}

/// Keeps one chip narrow enough that several files fit before the horizontal
/// scroll takes over. The full name remains available as hover text.
fn chip_name(name: &str) -> String {
    const MAX_CHARS: usize = 28;
    let mut chars = name.chars();
    let prefix: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

const ARCHIVE_DISTANCE: f32 = 36.;
const ARCHIVE_EXIT: f32 = 220.;

/// Action id returned by the `egui-notify` toast for destructive storage
/// recovery. Kept in the crate root so both the toast and its modal agree.
pub(crate) const STORAGE_RESET_ACTION: u32 = 1;

/// What a right-drag archive gesture removes from the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ArchiveTarget {
    /// Chat or workspace-session rows. Multi-select only applies to Chat rows.
    Sessions(Vec<usize>),
    /// A named workspace header; archiving hides the container and all its rows.
    Workspace(usize),
    /// A structural node and every session below it. Its child rows follow the
    /// same slide/fade animation as the node row.
    Node { workspace: usize, node: u64 },
}

struct ArchiveSwipe {
    target: ArchiveTarget,
    start: Pos2,
    offset: f32,
    release: Option<(f64, bool)>,
}

impl ArchiveSwipe {
    fn affects_session(&self, index: usize) -> bool {
        matches!(&self.target, ArchiveTarget::Sessions(rows) if rows.contains(&index))
    }

    fn affects_workspace(&self, index: usize) -> bool {
        matches!(&self.target, ArchiveTarget::Workspace(workspace) if *workspace == index)
    }

    fn affects_node(&self, workspace: usize, node: u64) -> bool {
        matches!(
            &self.target,
            ArchiveTarget::Node {
                workspace: owner,
                node: id,
            } if *owner == workspace && *id == node
        )
    }

    fn update_offset(&mut self, position: Pos2, scale: f32) {
        self.offset = ((position.x - self.start.x) / scale).clamp(0., ARCHIVE_EXIT);
    }

    fn finish(&mut self, time: f64, released: bool) {
        self.release = Some((time, released && self.offset >= ARCHIVE_DISTANCE));
    }

    fn motion(&self, now: f64) -> (f32, f32, bool) {
        let (offset, finished) = if let Some((start, archive)) = self.release {
            let t = ((now - start) as f32 / 0.19).clamp(0., 1.);
            let eased = 1. - (1. - t).powi(3);
            let target = if archive { ARCHIVE_EXIT } else { 0. };
            (self.offset + (target - self.offset) * eased, t == 1.)
        } else {
            (self.offset, false)
        };
        (offset, (1. - offset / ARCHIVE_EXIT).clamp(0., 1.), finished)
    }
}

enum ShareScope {
    Pair,
    Session,
}

#[derive(Clone, Copy)]
enum ShareAction {
    Text,
    Markdown,
    Image,
}

#[derive(Clone, Copy)]
enum ImageKind {
    Pair,
    Screenshot,
}

struct ImageJob {
    kind: ImageKind,
    result: mpsc::Receiver<io::Result<image_output::Artifact>>,
}

enum Notice {
    Text(Cow<'static, str>),
    Error(Cow<'static, str>),
    /// The store opened, but its metadata was rejected. The toast offers a
    /// destructive reset only while a recovery handle is still available.
    StorageUnavailable(Cow<'static, str>),
    SavedImage(ImageKind, image_output::Artifact),
}

impl From<&'static str> for Notice {
    fn from(text: &'static str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Notice {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

struct Harness {
    #[cfg(not(target_arch = "wasm32"))]
    fonts: egui::FontDefinitions,
    #[cfg(not(target_arch = "wasm32"))]
    window_controls: window_controls::WindowControls,
    sidebar_pinned: bool,
    sidebar_hovered: bool,
    sidebar_motion: SidebarMotion,
    #[cfg(target_arch = "wasm32")]
    web_sidebar_dismissed: bool,
    archive_swipe: Option<ArchiveSwipe>,
    textures: HashMap<&'static str, egui::TextureHandle>,
    /// Browser state belongs to this dock's tab ids and is never persisted.
    browsers: HashMap<u64, dock::browser::Session>,
    terminals: HashMap<u64, terminal::Session>,
    /// Per-terminal-tab connection draft. Keeping it here (rather than in the
    /// live session) lets the tab menu reopen with the last URL even after a
    /// reconnect drops the old backend.
    terminal_drafts: HashMap<u64, terminal::Draft>,
    terminal_settings: Option<u64>,
    /// Active terminal bodies from the previous frame, used by the raw-input
    /// hook to claim a content-area right-click before egui_xterm sees it.
    terminal_pane_rects: Vec<(u64, Rect)>,
    /// Anchor of the terminal content-area menu. It lives across frames while
    /// the popup is open; the terminal view clears it when the popup closes or
    /// a row is chosen.
    terminal_context_click: Option<(u64, Pos2)>,
    /// True on the frame the right-click was claimed, so the popup is force-opened
    /// exactly once; later frames rely on egui's own open memory.
    terminal_menu_fresh: bool,
    theme_kind: theme::ThemeKind,
    workspace_open: bool,
    chats_open: bool,
    selected: usize,
    selected_chats: Vec<usize>,
    book: Book,
    store: Box<dyn SessionStore>,
    /// Present only when the on-disk/tab store failed validation. The reset
    /// action uses this handle to delete the bad session files.
    storage_recovery: Option<session_ui::StorageRecovery>,
    conversations: Vec<Conversation>,
    controls: SessionControls,
    muted: bool,
    /// Microphone/transcription state machine. Recording and transcription both
    /// run off the UI thread; `poll_voice` advances this once per frame.
    voice: VoiceInput,
    panes: PaneTree,
    /// UI-side queue for the `harness_pane` model tool. Requests arrive from
    /// the rig worker and are executed on this thread before the dock draws.
    pane_control: pane_control::Control,
    /// Native shell workers send approval requests here. The receiver lives in
    /// `SessionControls`; the worker blocks, never the egui thread.
    approval_tx: mpsc::Sender<crate::capabilities::policy::ApprovalRequest>,
    /// Native background jobs shared by the tool surface and the session UI.
    background: crate::workspace::background::Background,
    pane_bounds: Rect,
    /// True from the press on a dock separator until the primary button is
    /// released. Formula overlays and background math work are suspended for
    /// the whole gesture: a separator drag is not a text selection and must
    /// not re-lay out or re-upload formulas.
    pane_resizing: bool,
    search: String,
    draft: String,
    draft_focused: bool,
    chat_sort: Sort,
    workspace_sort: Sort,
    bookmark_filter: bool,
    status: Notice,
    image_job: Option<ImageJob>,
    toasts: egui_notify::Toasts,
    toast_textures: icons::ToastTextures,
    /// The saved-image link is an action, not a notification; it stays in the
    /// composer until dismissed so the directory can still be opened.
    saved_image: Option<(ImageKind, image_output::Artifact)>,
    md_cache: CommonMarkCache,
    mermaid: mermaid::MermaidCache,
    favicons: reply_meta::FaviconCache,
    math: std::rc::Rc<math::MathCache>,
    code: std::rc::Rc<code_block::CodeHighlighter>,
    markdown_docs: HashMap<PathBuf, Result<String, String>>,
    /// Open text/code editor tabs, keyed by absolute path. A read error is
    /// cached here too so the tab can explain why it is unavailable.
    editor_docs: HashMap<PathBuf, Result<editor::EditorDoc, String>>,
    /// Unsaved Rhai buffers keyed by provider category and ID. Saved text is in Book.
    script_docs: HashMap<adapter_editor::AdapterScript, editor::EditorDoc>,
    /// Open prompt buffers, keyed by registry ID rather than by dock location.
    prompt_docs: HashMap<prompts::Prompt, editor::EditorDoc>,
    /// One-shot keyboard focus after the dock has activated a requested prompt tab.
    focus_prompt_editor: Option<prompts::Prompt>,
    /// Pending metadata write for a dock change made during a pointer drag.
    layout_dirty: Option<f64>,
    /// A view requested from settings or inside a pane; the dock is
    /// borrowed out while panes draw, so the split runs after `put_dock`.
    pending_view: Option<PaneContent>,
    /// Tabs whose close was requested during this draw. Cleanup runs after the
    /// dock is put back so the "last tab showing this view" check sees the
    /// final tree, matching `harness_pane` close semantics. Populated only on
    /// actual close events; no per-frame layout diff is needed.
    pending_dock_closes: Vec<(u64, PaneContent)>,
    keymap: keymap::Keymap,
    focus_composer: bool,
    /// A secondary click captured at frame start. The tree widget consumes pointer
    /// clicks over a node, so the row menu remembers the click before rendering.
    tree_context_click: Option<Pos2>,
    math_warmup: MathWarmup,
    /// Thread whose formulas were already queued at the selected-session
    /// priority, so switching back does not re-parse the same page every frame.
    warmed_thread: Option<u64>,
}

/// Background warm-up for formula textures.
///
/// The latest page of every session is measured and then read one page at a
/// time, longest session first. Reading happens on the UI thread but in small
/// steps; layout and rasterization are time-sliced by `MathCache::pump`. Only
/// the page that appears on opening is warmed: older history stays lazy and is
/// rendered on demand, so startup never pays for a whole transcript.
#[derive(Default)]
struct MathWarmup {
    enabled: bool,
    phase: WarmupPhase,
    next_at: f64,
    measure: Vec<(usize, u64)>,
    lengths: Vec<(usize, u64)>,
    render: Vec<(usize, u64)>,
    cursor: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WarmupPhase {
    #[default]
    Idle,
    Measure,
    Render,
    Done,
}

/// Body text size for a UI font multiplier. Answers and Markdown panes wrap
/// their content in `roomy_style`, so body math is laid out at this size;
/// warming must use the same value or cache keys never match the formulas.
fn answer_body_size(font_scale: f32) -> f32 {
    theme::Typography::default().body * font_scale
}

impl MathWarmup {
    fn new(book: &sessions::Book) -> Self {
        let measure = book
            .sessions
            .iter()
            .enumerate()
            .filter(|(index, _)| book.is_visible(*index))
            .map(|(index, session)| (index, session.thread().id))
            .collect();
        Self {
            enabled: !cfg!(test),
            phase: WarmupPhase::Measure,
            next_at: 1.0,
            measure,
            lengths: Vec::new(),
            render: Vec::new(),
            cursor: 0,
        }
    }
}

/// One frame's outcome of the terminal connection dialog. The draft is edited
/// in place in `Harness::terminal_drafts`, so closing the dialog without
/// applying still preserves the URL and protocol for the next open.
enum TerminalSettingsAction {
    KeepOpen,
    Apply,
    Close,
    Invalid(terminal::GatewayError),
}

/// One visible row of the file tree, captured while `egui_ltreeview` draws.
/// `egui_ltreeview` 0.10 does not create AccessKit nodes for rows, so the
/// caller overlays one focusable descriptor per row after the tree returns.
#[derive(Debug)]
struct A11yTreeRow {
    rect: Rect,
    path: String,
    label: String,
    is_dir: bool,
    open: bool,
    depth: usize,
}

/// Semantic activation requested from the accessibility tree for one file row.
#[derive(Debug)]
enum FileRowAction {
    Open(String),
    SetOpen(String, bool),
}

/// References shared by every level of the recursive tree render.
struct TreeCtx<'a, 'art> {
    art: &'a Art<'art>,
    rows: &'a std::cell::RefCell<Vec<(Rect, String)>>,
    a11y_rows: &'a std::cell::RefCell<Vec<A11yTreeRow>>,
    default_open: file_tree::FileTreeDefault,
}

struct WorkspaceRowOutcome {
    clicked: bool,
    swipe_start: Option<Pos2>,
}

struct NodeRowOutcome {
    create: bool,
    swipe_start: Option<Pos2>,
}

/// Archive affordances for a node row: the swipe state to render plus whether
/// a new gesture may start.
struct NodeArchive<'a> {
    swipe: Option<&'a ArchiveSwipe>,
    can_start: bool,
}

struct HeaderArchive<'a> {
    swipe: Option<&'a ArchiveSwipe>,
    can_start: bool,
}

/// Tooltips for the one or two creation buttons after a header title. Named
/// workspaces offer both a session and a node entry; group headers and Chat
/// only offer their own session/workspace entry. `level` is the header's
/// zero-based accessibility depth (group headers sit at 0, named workspaces
/// at 1).
struct HeaderCreate<'a> {
    session: &'a str,
    node: Option<&'a str>,
    level: usize,
}

struct HeaderAction {
    create: bool,
    create_node: bool,
    swipe_start: Option<Pos2>,
}

/// Window-derived layout scale shared by the frame loop and config hot reload,
/// so a theme applied from TOML re-themes diagrams at the same size.
fn layout_scale(ctx: &egui::Context) -> f32 {
    (ctx.viewport_rect().width() / 950.).clamp(0.68, 1.)
}

fn load_art(ctx: &egui::Context, dark: bool) -> HashMap<&'static str, egui::TextureHandle> {
    let pixels = image::load_from_memory_with_format(
        include_bytes!("../assets/avatar.png"),
        image::ImageFormat::Png,
    )
    .expect("valid embedded avatar PNG")
    .into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw());
    let avatar = ctx.load_texture("avatar", image, egui::TextureOptions::LINEAR);
    std::iter::once(("avatar", avatar))
        .chain(icons::controls(ctx, Palette::new(dark).ink))
        .chain(conversation::jump_icons(ctx, dark))
        .collect()
}

#[cfg(all(test, target_arch = "wasm32"))]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

#[cfg(test)]
mod layout_tests;
