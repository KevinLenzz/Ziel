//! Conversation transcript state, rendering and navigation.

use crate::{
    ShareAction,
    marker_rail::MarkerRail,
    reasoning,
    reply_meta::SourceRef,
    session_status::{LlmConnection, TaskStatus},
    session_store::ReplyVersion,
};

mod pair;
mod render;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use render::jump_icons;

pub(crate) struct Pair {
    pub question: String,
    pub answer: String,
    reasoning: Option<reasoning::Reasoning>,
    pub bookmarked: bool,
    /// File names attached to this turn; contents live only in the send that
    /// produced it, so the transcript can still show what was attached.
    pub attachments: Vec<String>,
    pub created_at: Option<i64>,
    pub sources: Vec<SourceRef>,
    pub notices: Vec<crate::attachment_flow::ReplyNotice>,
    alternatives: Vec<ReplyVersion>,
    /// Newly generated historical versions are revealed in place for this visit.
    reveal_alternative: Option<usize>,
    hidden: bool,
    editing: bool,
}

#[derive(Default)]
struct MessageStarts {
    question: Option<f32>,
    answer: Option<f32>,
}

pub(crate) enum PairAction {
    Share(ShareAction),
    Regenerate,
    Edited,
    Remember,
    LoadEarlier,
    StopPending,
    OpenSource(String),
}

/// An in-flight request: normal sends render at the end, regenerations inline.
#[derive(Clone, Copy)]
pub(crate) struct PendingView<'a> {
    pub regenerates: Option<usize>,
    pub question: &'a str,
    pub attachments: &'a [String],
    pub progress: &'a str,
    pub notices: &'a [crate::attachment_flow::ReplyNotice],
    pub reasoning: Option<&'a reasoning::Update>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jump {
    Pair(usize),
    LatestQuestion,
    LatestAnswer,
    Bottom,
    FollowLatest,
}

#[derive(Default)]
pub(crate) struct Conversation {
    pub pairs: Vec<Pair>,
    /// If the store rejected a failed turn, keep its last preview until the
    /// next accepted send. It has no transcript index or editable actions.
    pub unsaved_failure: Option<Pair>,
    pub task_status: TaskStatus,
    pub llm_connection: Option<LlmConnection>,
    pub first: usize,
    pub loaded: bool,
    jump: Option<Jump>,
    active: Option<usize>,
    marker_rail: MarkerRail,
    /// Sticky reading mode for this conversation; independent of the pending reply's lifetime.
    follow: bool,
}
