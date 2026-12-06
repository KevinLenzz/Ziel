//! Persistent session identities and context construction, independent of egui and transport.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use crate::{
    ai_config::{AiConfig, Permission},
    i18n::Lang,
    provider::{ModelDescriptor, ModelKey, Role},
    session_store::{SessionStore, StoredPair},
    session_worktree::Worktree,
    workspace_context::WorkspaceContext,
};

mod book;
mod context;
pub(crate) mod export;
pub(crate) mod jobs;
pub(crate) mod message_queue;
pub(crate) mod prompts;
pub(crate) mod reasoning;
pub(crate) mod reply_meta;
pub(crate) mod status;
pub(crate) mod store;
#[cfg(test)]
mod tests;
mod thread;
pub(crate) mod worktree;

pub(super) const PAGE_SIZE: usize = 24;
pub(super) const CHAT_CONTAINER: usize = 0;
const EXAMPLE_WORKSPACE: &str = "示例工作区";
const DEMO_BUDGET: usize = 16_384;

/// The exclusive history boundary for a request. A replay never consumes the
/// selected answer or anything later, even if they are in a stored summary.
#[derive(Clone, Copy, Default)]
pub(super) enum History {
    #[default]
    Latest,
    Before(usize),
}
const MAX_SUBAGENT_DEPTH: usize = 3;
const MAX_ACTIVE_CHILDREN: usize = 4;

/// Name of the built-in, non-deletable node template. It exists so a Git
/// repository node can be created without retyping the built-in prompt.
pub(super) const REPO_NODE_TEMPLATE_NAME: &str = "Repo Node";

/// Built-in prompt for Git repository nodes. Kept out of the i18n table because
/// it is model-facing content, not interface chrome, but it still follows the
/// active interface language.
pub(super) const fn repo_node_prompt(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => {
            "这是一个 Git 仓库节点（Repo Node）。所有文件操作和代码修改都必须限制在该仓库内；修改前先阅读相关文件并确认当前分支，保留未提交的改动；只有在用户明确要求时才提交、推送或切换分支。用 Diff 视图检查变更，需要并行开发时使用独立 worktree 会话。"
        }
        Lang::En => {
            "This is a Git repository node (Repo Node). Keep every file operation and edit inside this repository. Read the relevant files and confirm the current branch before editing, preserve uncommitted work, and only commit, push, or switch branches when the user explicitly asks. Inspect changes in the Diff view and use isolated worktree sessions for parallel work."
        }
    }
}

/// A node owned by a named workspace. Its folder is a relative path inside the
/// workspace root; only `repo` nodes expose Git concepts (worktree, Diff,
/// branching) in the UI and session dialogs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Node {
    pub id: u64,
    pub title: String,
    pub folder: String,
    pub prompt: String,
    pub repo: bool,
}

/// A user-editable prompt preset for the New Node dialog. The built-in
/// `Repo Node` template is not stored here; it is always offered first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct NodeTemplate {
    pub name: String,
    pub prompt: String,
}

/// A user-provided skill stored in the shared configuration. Built-in skills
/// remain compiled into the binary; these entries are editable, work on both
/// targets, and are treated as user-authored rather than built-in instructions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LocalSkill {
    pub name: String,
    #[serde(default)]
    pub summary: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeError {
    MissingName,
    MissingFolder,
    MissingPrompt,
    FolderAbsolute,
    FolderEscapes,
    FolderBackslash,
    Duplicate,
    UnknownWorkspace,
    IdExhausted,
}

impl std::fmt::Display for NodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::MissingName => "节点名不能为空",
            Self::MissingFolder => "节点子文件夹不能为空",
            Self::MissingPrompt => "节点提示词不能为空",
            Self::FolderAbsolute => "子文件夹必须是相对路径",
            Self::FolderEscapes => "子文件夹不能包含 .. 或跳出工作区",
            Self::FolderBackslash => "请用 / 分隔子文件夹",
            Self::Duplicate => "该工作区已有同名节点",
            Self::UnknownWorkspace => "节点所属工作区无效",
            Self::IdExhausted => "节点编号已用尽",
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Workspace {
    pub title: String,
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub default_config: Option<AiConfig>,
    /// General Chat is a real container, but must not write automatic memory.
    pub auto_memory: bool,
    /// Archived workspaces stay in the book (and keep their transcripts) but
    /// are hidden from the sidebar until restored in 「更多 → 归档」.
    #[serde(default)]
    pub archived: bool,
    /// Structural nodes owned by this workspace. Sessions reference them by
    /// stable id, so reordering or deleting a node never remaps transcripts.
    #[serde(default)]
    pub nodes: Vec<Node>,
}

/// A user-authored goal attached to one session. It is conversation state, not
/// configuration, so it lives in metadata and never in the TOML document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Goal {
    pub objective: String,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Session {
    pub title: String,
    pub workspace: usize,
    /// Owning node id inside `workspace`; `None` means the session lives
    /// directly under the workspace or the Chat container.
    #[serde(default)]
    pub node: Option<u64>,
    pub active: usize,
    pub threads: Vec<Thread>,
    pub config: AiConfig,
    pub worktree: Option<Worktree>,
    pub archived: bool,
    pub parent: Option<u64>,
    /// Optional persistent objective. Paused goals stay visible but are not
    /// injected into new requests.
    #[serde(default)]
    pub goal: Option<Goal>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Thread {
    pub id: u64,
    pub name: String,
    pub forked_from: Option<u64>,
    #[serde(default)]
    inherited: usize,
    #[serde(default)]
    bookmarks: BTreeSet<usize>,
    summary: Option<Summary>,
    inbox: Vec<Message>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Summary {
    pub(crate) through: usize,
    pub(crate) text: String,
}

#[derive(Serialize, Deserialize)]
struct Message {
    from: u64,
    summary: bool,
    body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct MemoryRef {
    pub thread: u64,
    pub index: usize,
}

#[derive(Serialize, Deserialize)]
pub(super) struct UserMemory {
    source: MemoryRef,
    pub pair: StoredPair,
}

/// An editable model endpoint in the same settings record as the other providers.
/// Do not derive Debug: this row contains credentials.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct ModelProviderSettings {
    pub base: String,
    #[serde(default)]
    pub api_key: String,
}

impl ModelProviderSettings {
    pub fn endpoint_id(&self) -> Option<String> {
        use crate::provider::Provider as _;
        crate::provider_transport::Endpoint::new(self.base.trim(), "")
            .ok()
            .map(|endpoint| endpoint.id().to_owned())
    }

    pub fn endpoint(&self) -> Result<crate::provider_transport::Endpoint, String> {
        crate::provider_transport::Endpoint::new(self.base.trim(), self.api_key.trim())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Book {
    version: u32,
    next_id: u64,
    pub workspaces: Vec<Workspace>,
    pub sessions: Vec<Session>,
    pub default_config: AiConfig,
    #[serde(default)]
    pub last_session: Option<usize>,
    #[serde(default)]
    model_cache: Vec<ModelKey>,
    pub user_memory: Vec<UserMemory>,
    /// Archived structural nodes. Kept as state (not configuration) so the TOML
    /// mirror does not turn archive flags into editable settings. Node ids are
    /// global and monotonic, matching `next_id`.
    #[serde(default)]
    pub archived_nodes: HashSet<u64>,
    #[serde(default)]
    pub model_providers: Vec<ModelProviderSettings>,
    // Read-only migrations for the old single-URL and multiple-URL formats.
    #[serde(default, skip_serializing)]
    endpoint_base: String,
    #[serde(default, skip_serializing)]
    endpoint_bases: Vec<String>,
    /// UI language, persisted as a global setting.
    #[serde(default)]
    pub language: crate::i18n::Lang,
    /// Selected visual theme, persisted globally.
    #[serde(default)]
    pub theme: crate::theme::ThemeKind,
    /// Theme used when the sidebar toggle switches to light. Kept separate from
    /// the active `theme` so toggling does not reset the user's choices.
    #[serde(default = "default_light_theme")]
    pub light_theme: crate::theme::ThemeKind,
    /// Theme used when the sidebar toggle switches to dark.
    #[serde(default = "default_dark_theme")]
    pub dark_theme: crate::theme::ThemeKind,
    /// UI body size in egui points. Kept separate from the window layout scale
    /// so resizing the window never changes the reading size.
    #[serde(default = "default_ui_font_size")]
    pub font_size: f32,
    /// Code-block colors; independent from `theme` and edited in `更多 → 代码块`.
    #[serde(default)]
    pub code_theme: crate::theme::CodeTheme,
    /// How a newly opened Files tree starts (root level, fully open or closed).
    #[serde(default)]
    pub file_tree_default: crate::file_tree::FileTreeDefault,
    /// Editor long-line behavior: soft wrap or keep logical lines intact.
    #[serde(default)]
    pub editor_wrap: crate::editor::SoftWrap,
    /// Pluggable web search/fetch providers with user-editable Rhai adapters.
    #[serde(default = "crate::websearch::default_web_providers")]
    pub web_providers: Vec<crate::websearch::WebProvider>,
    /// Pluggable speech-to-text providers driven by Rhai adapters. Keys are
    /// persisted with the book, like web provider keys.
    #[serde(default = "crate::voice::default_voice_providers")]
    pub voice_providers: Vec<crate::voice::VoiceProvider>,
    /// Image-recognition providers used when the chat model cannot see.
    #[serde(default = "crate::vision::default_image_providers")]
    pub image_providers: Vec<crate::vision::ImageProvider>,
    /// Provider selected for image fallback; `None` keeps the keyless/first rule.
    #[serde(default)]
    pub active_image_provider: Option<u64>,
    /// Custom document parsers for formats without a built-in extractor.
    #[serde(default)]
    pub doc_providers: Vec<crate::documents::DocProvider>,
    /// Provider selected for document fallback.
    #[serde(default)]
    pub active_doc_provider: Option<u64>,
    /// Opt-in `agent-desktop` CLI bridge. The wasm build never registers the
    /// tool, but the configuration stays in the shared book/TOML.
    #[serde(default)]
    pub desktop: crate::desktop::DesktopConfig,
    /// User-configured Model Context Protocol servers. stdio rows are native
    /// only; HTTP rows are shared with the browser build subject to CORS.
    #[serde(default)]
    pub mcp_servers: Vec<crate::mcp::McpServer>,
    /// Optional language hint sent to the speech adapter (for example `zh`);
    /// empty means auto-detect.
    #[serde(default)]
    pub voice_language: String,
    /// Overrides for the default keyboard map; empty means use the built-in map.
    #[serde(default)]
    pub keybindings: Vec<crate::keymap::KeyBindingRecord>,
    /// User-authored skills. Unlike built-in prompts, these are ordinary config
    /// rows and can be added, edited, or removed from the Skills settings page.
    #[serde(default)]
    pub local_skills: Vec<LocalSkill>,
    /// Prompt presets for the New Node dialog. The built-in `Repo Node`
    /// template is always available and is not stored in this list.
    #[serde(default)]
    pub node_templates: Vec<NodeTemplate>,
    /// TOML is the sole persisted source for these overrides on both targets.
    #[serde(skip)]
    pub prompts: crate::prompts::Prompts,
    /// Per-session dock layout (splits, tabs, focus), keyed by the session's
    /// root thread id. Conversation state: it stays out of the TOML mirror and
    /// is pruned whenever its session is deleted.
    #[serde(default)]
    pub layouts: BTreeMap<u64, crate::layout::DockLayout>,
}

fn default_ui_font_size() -> f32 {
    crate::theme::DEFAULT_UI_FONT_SIZE
}

fn default_light_theme() -> crate::theme::ThemeKind {
    crate::theme::ThemeKind::DefaultLight
}

fn default_dark_theme() -> crate::theme::ThemeKind {
    crate::theme::ThemeKind::DefaultDark
}

/// Result of a permanent deletion. `sessions` holds the removed indices in the
/// old vector, ascending; the UI uses the remap helpers to keep its parallel
/// per-session state aligned with the shortened book.
pub(super) struct Deletion {
    pub sessions: Vec<usize>,
    /// Thread ids whose transcript data was removed from the store.
    pub threads: Vec<u64>,
    /// Removed workspace index, when the deletion was workspace-wide.
    pub workspace: Option<usize>,
    /// Store failures. The metadata is still removed so a half-deleted session
    /// cannot reappear in the sidebar; callers report these as warnings.
    pub failures: Vec<String>,
}

impl Deletion {
    /// Maps an old session index to its new position, or `None` if removed.
    pub fn remap_session(&self, index: usize) -> Option<usize> {
        if self.sessions.binary_search(&index).is_ok() {
            None
        } else {
            Some(index - self.sessions.partition_point(|&removed| removed < index))
        }
    }

    /// Maps an old workspace index to its new position, or `None` if removed.
    pub fn remap_workspace(&self, index: usize) -> Option<usize> {
        match self.workspace {
            Some(removed) if index == removed => None,
            Some(removed) if index > removed => Some(index - 1),
            _ => Some(index),
        }
    }
}

/// Validates the node folder as a strictly relative path. Backslashes are
/// rejected so Linux, Web and a future Windows build agree on one separator;
/// the check is string-based because wasm's `Path::is_absolute` is always
/// false and must not accept `/repo` as a scoped folder. `.` and forms such as
/// `./`, `./repo` and `repo/./` are legal; the root of the workspace is `.`.
pub(super) fn validate_node_folder(folder: &str) -> Result<(), NodeError> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err(NodeError::MissingFolder);
    }
    if folder.contains('\\') {
        return Err(NodeError::FolderBackslash);
    }
    if folder.starts_with('/')
        || (folder.as_bytes().get(1) == Some(&b':') && folder.as_bytes()[0].is_ascii_alphabetic())
    {
        return Err(NodeError::FolderAbsolute);
    }
    if folder.split('/').any(|part| part == "..") {
        return Err(NodeError::FolderEscapes);
    }
    Ok(())
}

/// Canonical form of a legal node folder. Empty and `.` components are removed
/// so `.`, `./`, `./repo` and `repo/./` all resolve to a stable path; an empty
/// result means the workspace root and is stored as `.`. This keeps worktree,
/// file and context code from having to special-case cosmetic forms.
pub(super) fn normalize_node_folder(folder: &str) -> Result<String, NodeError> {
    validate_node_folder(folder)?;
    let parts: Vec<&str> = folder
        .trim()
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    Ok(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

/// The migrated Repo Node must not collide with a node the user may have added
/// in a partially upgraded book.
fn unique_node_title(nodes: &[Node], base: &str) -> String {
    let used = |title: &str| {
        nodes
            .iter()
            .any(|node| node.title.trim().to_lowercase() == title.to_lowercase())
    };
    if !used(base) {
        return base.into();
    }
    for suffix in 2.. {
        let candidate = format!("{base} {suffix}");
        if !used(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}

impl Session {
    pub fn is_workspace_session(&self) -> bool {
        self.workspace != CHAT_CONTAINER
    }

    pub fn is_chat(&self) -> bool {
        self.workspace == CHAT_CONTAINER
    }

    pub fn thread(&self) -> &Thread {
        &self.threads[self.active]
    }

    pub fn thread_mut(&mut self) -> &mut Thread {
        &mut self.threads[self.active]
    }
}
