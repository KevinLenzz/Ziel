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
//! Actions change the pane layout, view caches, or write to an already-connected
//! terminal; they never open a shell or change a terminal gateway.
//! Prompt editors are user-opened and listed generically; the model cannot read
//! or discard drafts.
use std::{
    collections::VecDeque,
    fmt::Write as _,
    path::{Path, PathBuf},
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
pub(crate) const MAX_PENDING: usize = 64;
pub(crate) const DEFAULT_READ_CHARS: usize = 12_000;
pub(crate) const MAX_READ_CHARS: usize = 24_000;
pub(crate) const MAX_INPUT_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guide {
    Web,
    Voice,
    Image,
    Document,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ViewSpec {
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
pub(crate) enum Placement {
    /// Split in the first direction that fits, otherwise add a tab.
    Auto,
    Tab,
    Split(Direction),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    List,
    Read {
        pane: Option<u64>,
        max_chars: usize,
    },
    Input {
        pane: Option<u64>,
        text: String,
        submit: bool,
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
pub(crate) struct ToolArgs {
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
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub submit: Option<bool>,
}

struct Inner {
    queue: Mutex<VecDeque<Request>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// Cloneable handle held by the runtime tool. Each clone shares one UI queue.
#[derive(Clone)]
pub(crate) struct Control(Arc<Inner>);

pub(crate) struct Request {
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

pub(crate) fn view_name(content: &PaneContent) -> String {
    match content {
        PaneContent::Conversation => "conversation".into(),
        PaneContent::Diff => "diff".into(),
        PaneContent::Usage => "usage".into(),
        PaneContent::Terminal => "terminal".into(),
        PaneContent::Files => "files".into(),
        PaneContent::Browser => "browser".into(),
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

mod args;
mod harness;
#[cfg(test)]
mod tests;
