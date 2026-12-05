//! Shared text/code editor for workspace files and Book-backed documents.
//!
//! The Files tree opens every text file here (Markdown keeps its richer
//! rendered view). Native reads and writes the file on disk after checking it
//! stays inside the workspace; wasm has no local filesystem, so both paths
//! return a localized "unavailable" error instead of pretending.
//!
//! Highlighting reuses the Markdown code-block lexer and the user's code-block
//! theme — independent from the app theme. Completion is local and cheap:
//! language keywords plus identifiers already present in the document. No LSP,
//! no child process, no background thread.

use std::ops::Range;
use std::path::Path;

use eframe::egui::{
    self, Align, FontId, Key, Layout, Modifiers, RichText, ScrollArea, TextEdit, Ui,
};

use crate::{
    Art,
    code_block::{self, CodeHighlighter},
    i18n::{self, Key as I18nKey, Lang},
    theme::CodeTheme,
};

/// Same cap as the Markdown viewer: keeps one pathological file from freezing
/// the UI thread while laying out every glyph.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BYTES: u64 = 512 * 1024;
const MAX_COMPLETIONS: usize = 12;
const MIN_PREFIX: usize = 2;

/// Long-line behavior for the editor, mirroring Zed's soft-wrap choice. The
/// gutter is painted from the laid-out galley either way, so wrapped rows never
/// receive their own line number; only logical lines do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum SoftWrap {
    /// Wrap long lines at the editor width.
    Wrap,
    /// Keep logical lines intact and scroll horizontally.
    #[default]
    PreferLine,
}

/// One opened editor tab. `saved` is the baseline from the backing store and
/// what the dirty marker compares against; `language` is the canonical id from
/// [`code_block::language_id`] (unknown extensions keep their own label and
/// simply get no lexical colors).
pub(crate) struct EditorDoc {
    pub(crate) text: String,
    saved: String,
    language: Option<String>,
    language_label: String,
    completion: Completion,
}

#[derive(Clone, Default)]
struct Completion {
    open: bool,
    prefix: String,
    /// Byte range of the prefix being completed.
    range: Range<usize>,
    candidates: Vec<String>,
    selected: usize,
    /// Cursor position when the popup opened. Moving it without editing text
    /// (a click or arrow key) dismisses the popup.
    cursor: usize,
    /// Prefix dismissed with Esc; reopening waits for the identifier to change.
    suppressed: Option<String>,
}

/// Shared painting inputs for one editor frame. Grouped so the draw function
/// stays within clippy's argument limit and call sites read as one style.
pub(crate) struct EditorPaint<'a> {
    pub(crate) highlighter: &'a CodeHighlighter,
    pub(crate) theme: CodeTheme,
    pub(crate) font_size: f32,
    pub(crate) wrap: SoftWrap,
}

mod doc;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use doc::{read, save};
pub(crate) use view::{request_focus, show};
