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

use std::collections::HashSet;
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

impl EditorDoc {
    pub(crate) fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    pub(super) fn saved_text(&self) -> &str {
        &self.saved
    }

    /// A programmatic draft replacement invalidates completion byte ranges.
    pub(super) fn replace_text(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        self.completion = Completion::default();
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved.clone_from(&self.text);
    }

    fn replace_prefix(&mut self, completion: &Completion, candidate: &str) -> usize {
        self.text.replace_range(completion.range.clone(), candidate);
        self.text[..completion.range.start].chars().count() + candidate.chars().count()
    }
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

/// Reads a workspace text file. Returns a user-facing error for binaries,
/// invalid UTF-8 and oversized files; the caller shows it in the status line.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read(root: &Path, path: &Path, lang: Lang) -> Result<EditorDoc, String> {
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, I18nKey::EditorReadFailed)))?;
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, I18nKey::EditorReadFailed)))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(i18n::t(lang, I18nKey::EditorReadFailed).into());
    }
    let metadata = std::fs::metadata(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, I18nKey::EditorReadFailed)))?;
    if !metadata.is_file() {
        return Err(i18n::t(lang, I18nKey::EditorReadFailed).into());
    }
    if metadata.len() > MAX_BYTES {
        return Err(i18n::t(lang, I18nKey::EditorTooLarge).into());
    }
    let bytes = std::fs::read(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, I18nKey::EditorReadFailed)))?;
    if bytes.contains(&0) {
        return Err(i18n::t(lang, I18nKey::EditorBinary).into());
    }
    let text =
        String::from_utf8(bytes).map_err(|_| i18n::t(lang, I18nKey::EditorBinary).to_owned())?;
    Ok(EditorDoc::new(path, text))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read(_root: &Path, _path: &Path, lang: Lang) -> Result<EditorDoc, String> {
    Err(i18n::t(lang, I18nKey::EditorUnavailable).into())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save(_path: &Path, _text: &str) -> Result<(), String> {
    Err("The browser cannot write local files.".into())
}

impl EditorDoc {
    pub(crate) fn new(path: &Path, text: String) -> Self {
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        let language = code_block::language_id(extension);
        let language_label = code_block::display_language(extension).to_owned();
        Self {
            saved: text.clone(),
            text,
            language,
            language_label,
            completion: Completion::default(),
        }
    }
}

/// Shared painting inputs for one editor frame. Grouped so the draw function
/// stays within clippy's argument limit and call sites read as one style.
pub(crate) struct EditorPaint<'a> {
    pub(crate) highlighter: &'a CodeHighlighter,
    pub(crate) theme: CodeTheme,
    pub(crate) font_size: f32,
    pub(crate) wrap: SoftWrap,
}

/// Give the text field keyboard focus when activating a tab programmatically.
/// Call from the same UI scope as [`show`], before drawing the field.
pub(super) fn request_focus(ui: &Ui, path: &Path) {
    let id = editor_text_id(ui, path);
    ui.memory_mut(|memory| memory.request_focus(id));
}

fn editor_text_id(ui: &Ui, path: &Path) -> egui::Id {
    ui.make_persistent_id(("editor-text", path))
}

/// Renders the editor. Returns `true` when the user asked to save (button or
/// Ctrl+S); the caller owns persistence and reporting errors.
pub(crate) fn show(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    path: &Path,
    doc: &mut EditorDoc,
    paint: EditorPaint<'_>,
) -> bool {
    let mut save_requested = false;
    let title = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("text")
        .to_owned();
    ui.horizontal(|ui| {
        // Keep the save button on the right edge at every pane width: the title
        // gets what remains and truncates instead of pushing the controls out.

        let row_height = ui.spacing().interact_size.y;
        let reserved = 150. * art.scale;
        let title_width = (ui.available_width() - reserved).max(1.);
        ui.add_sized(
            [title_width, row_height],
            egui::Label::new(
                RichText::new(title.clone()).font(egui::TextStyle::Heading.resolve(ui.style())),
            )
            .truncate(),
        );
        if doc.is_dirty() {
            ui.label(RichText::new("●").color(art.colors.muted))
                .on_hover_text(i18n::t(lang, I18nKey::EditorUnsaved));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(i18n::t(lang, I18nKey::EditorSave))
                .on_hover_text(i18n::t(lang, I18nKey::EditorSaveHint))
                .clicked()
            {
                save_requested = true;
            }
            ui.weak(doc.language_label.clone());
        });
    });
    // The path gets its own row so a narrow pane cannot clip it or the save
    // controls; it truncates at the pane edge like the title does.
    ui.add(
        egui::Label::new(RichText::new(path.display().to_string()).color(art.colors.muted))
            .truncate(),
    );
    ui.separator();
    let text_id = editor_text_id(ui, path);
    // An unrelated editor pane must not consume the focused editor's shortcut.
    if ui.memory(|mem| mem.has_focus(text_id))
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::S))
    {
        save_requested = true;
    }

    let font = FontId::monospace(paint.font_size);
    let line_count = doc.text.lines().count().max(1) + usize::from(doc.text.ends_with('\n'));
    // Prefer-line mode needs the widest logical line so the ScrollArea can
    // scroll horizontally. Wrapped mode uses the available width instead.
    let longest_line = doc
        .text
        .lines()
        .max_by_key(|line| line.chars().count())
        .unwrap_or("");
    let content_width = ui
        .painter()
        .layout_no_wrap(
            longest_line.to_owned(),
            font.clone(),
            egui::Color32::TRANSPARENT,
        )
        .size()
        .x;
    // Reserve a gutter wide enough for the largest line number.
    let gutter_width = ui
        .painter()
        .layout_no_wrap(
            "0".repeat(line_count.to_string().len()),
            font.clone(),
            egui::Color32::TRANSPARENT,
        )
        .size()
        .x
        + 18.;
    let language = doc.language.clone();
    let scroll_id = ui.make_persistent_id(("editor-scroll", path));

    // Completion keys must be consumed before TextEdit sees them, otherwise
    // Enter adds a newline and Tab moves focus.
    let mut accept = None;
    if doc.completion.open {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            doc.completion.open = false;
            doc.completion.suppressed = Some(doc.completion.prefix.clone());
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            doc.completion.selected =
                (doc.completion.selected + 1) % doc.completion.candidates.len().max(1);
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowUp)) {
            let len = doc.completion.candidates.len().max(1);
            doc.completion.selected = (doc.completion.selected + len - 1) % len;
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab))
            || ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
        {
            accept = Some(doc.completion.selected);
        }
    }

    let mut cursor_rect = None;
    let mut cursor_index = 0;
    // Wrapped text must not keep a horizontal scroll region: its width is the
    // pane viewport, so narrowing the pane rewraps instead of scrolling sideways.
    if paint.wrap == SoftWrap::PreferLine {
        // Floating bars stay at opacity 0 until hover, so a clipped line looks
        // like it cannot scroll. A solid bar reserves its lane and stays visible.
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
    }
    let scroll = match paint.wrap {
        SoftWrap::Wrap => ScrollArea::vertical(),
        SoftWrap::PreferLine => ScrollArea::both(),
    };
    scroll
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let viewport = ui.available_rect_before_wrap();
            let text_width = (viewport.width() - gutter_width).max(1.);
            // The gutter and TextEdit share this viewport's top. A spacer in
            // the vertical layout advances y, not x, so reserve the gutter by
            // offsetting the editor's own bounds instead.
            let text_origin = viewport.min + egui::vec2(gutter_width, 0.);
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                let text = text.as_str();
                let highlight = paint
                    .highlighter
                    .highlight(language.as_deref().unwrap_or("text"), text);
                let max_width = match paint.wrap {
                    SoftWrap::Wrap => wrap_width.max(1.),
                    SoftWrap::PreferLine => f32::INFINITY,
                };
                let job = code_block::layout_job(
                    text,
                    &highlight.spans,
                    paint.theme,
                    font.clone(),
                    max_width,
                );
                ui.painter().layout_job(job)
            };
            let desired_width = match paint.wrap {
                // No floor above the pane: a floor overflows a narrow pane
                // instead of wrapping.
                SoftWrap::Wrap => text_width,
                SoftWrap::PreferLine => content_width.max(text_width),
            };
            let output = ui
                .scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        text_origin,
                        egui::vec2(desired_width, viewport.height()),
                    )),
                    |ui| {
                        TextEdit::multiline(&mut doc.text)
                            .id(text_id)
                            .code_editor()
                            .desired_rows(line_count.max(12))
                            .desired_width(desired_width)
                            .layouter(&mut layouter)
                            .show(ui)
                    },
                )
                .inner;
            output
                .response
                .ctx
                .accesskit_node_builder(output.response.id, |node| {
                    node.set_label(title.clone());
                });
            crate::clipboard::edit_menu(&output.response, art.scale);
            // Numbers come from the laid-out galley: wrapped continuations
            // get no number, so the gutter always marks real logical lines.
            paint_line_numbers(
                ui,
                text_origin.x - 6.,
                output.galley_pos.y,
                &output.galley,
                &font,
                art.colors.muted,
            );
            let edited = output.response.changed();
            if let Some(range) = output.cursor_range {
                cursor_index = range.primary.index.0;
                let cursor = eframe::egui::text::CCursor::new(cursor_index);
                let local = output.galley.pos_from_cursor(cursor);
                cursor_rect = Some(local.translate(output.galley_pos.to_vec2()));
            }
            if let Some(index) = accept {
                let candidate = doc.completion.candidates.get(index).cloned();
                if let Some(candidate) = candidate {
                    let completion = std::mem::take(&mut doc.completion);
                    let new_index = doc.replace_prefix(&completion, &candidate);
                    let mut state = output.state;
                    state
                        .cursor
                        .set_char_range(Some(egui::text_selection::CCursorRange::one(
                            eframe::egui::text::CCursor::new(new_index),
                        )));
                    state.store(ui.ctx(), text_id);
                }
            } else if output.response.has_focus() {
                if edited {
                    doc.refresh_completion(cursor_index, true, language.as_deref());
                } else if doc.completion.open && doc.completion.cursor != cursor_index {
                    // A click or caret move without typing must not keep (or
                    // reopen) the popup on the token under the pointer.
                    doc.dismiss_completion_on_cursor_move(cursor_index);
                }
            }
        });

    if doc.completion.open
        && !doc.completion.candidates.is_empty()
        && let Some(rect) = cursor_rect
    {
        let mut clicked = None;
        egui::Area::new(ui.make_persistent_id(("editor-completions", path)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.left_bottom() + egui::vec2(0., 4.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(160.);
                    for (index, candidate) in doc.completion.candidates.iter().enumerate() {
                        if ui
                            .selectable_label(index == doc.completion.selected, candidate)
                            .clicked()
                        {
                            clicked = Some(index);
                        }
                    }
                });
            });
        if let Some(index) = clicked
            && let Some(candidate) = doc.completion.candidates.get(index).cloned()
        {
            let completion = std::mem::take(&mut doc.completion);
            let new_index = doc.replace_prefix(&completion, &candidate);
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), text_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text_selection::CCursorRange::one(
                        eframe::egui::text::CCursor::new(new_index),
                    )));
                state.store(ui.ctx(), text_id);
            }
            ui.ctx().request_repaint();
        }
    }

    save_requested
}

impl EditorDoc {
    /// Dismisses the popup when the caret moved without a text edit. Clicking a
    /// token (or an arrow-key caret move) must not show completions for it;
    /// only typing refreshes the list.
    fn dismiss_completion_on_cursor_move(&mut self, cursor_index: usize) {
        if self.completion.open && self.completion.cursor != cursor_index {
            self.completion.open = false;
            self.completion.suppressed = None;
        }
    }

    /// Refreshes the completion popup from the cursor position. `prefix` is the
    /// identifier ending at the cursor; a new identifier clears a previous Esc
    /// dismissal, and shorter-than-two prefixes never open the popup.
    fn refresh_completion(&mut self, cursor_index: usize, edited: bool, language: Option<&str>) {
        self.completion.cursor = cursor_index;
        let byte = self
            .text
            .char_indices()
            .nth(cursor_index)
            .map_or(self.text.len(), |(byte, _)| byte);
        let start = self.text[..byte]
            .char_indices()
            .rev()
            .take_while(|(_, ch)| is_identifier_char(*ch))
            .last()
            .map_or(byte, |(start, _)| start);
        let prefix = self.text[start..byte].to_owned();
        if prefix.chars().count() < MIN_PREFIX {
            self.completion.open = false;
            self.completion.suppressed = None;
            return;
        }
        if self.completion.suppressed.as_deref() == Some(prefix.as_str()) && !edited {
            self.completion.open = false;
            return;
        }
        self.completion.suppressed = None;
        let candidates = completion_candidates(language, &self.text, &prefix);
        self.completion.open = !candidates.is_empty();
        self.completion.selected = 0;
        self.completion.prefix = prefix;
        self.completion.range = start..byte;
        self.completion.candidates = candidates;
    }
}

fn is_identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// One entry per logical line: its 1-based number and the y offset of its first
/// visual row relative to the galley. Wrapped continuations are skipped because
/// only a row following a `\n` starts a new logical line.
fn logical_line_starts(galley: &egui::Galley) -> Vec<(usize, f32)> {
    let mut lines = Vec::new();
    let mut line = 1;
    let mut at_start = true;
    for placed in &galley.rows {
        if at_start {
            lines.push((line, placed.pos.y));
            line += 1;
        }
        at_start = placed.ends_with_newline;
    }
    lines
}

/// Paints one number per logical line in the gutter. Wrapped continuation rows
/// belong to the line above and intentionally receive no number.
fn paint_line_numbers(
    ui: &Ui,
    right: f32,
    top: f32,
    galley: &egui::Galley,
    font: &FontId,
    color: egui::Color32,
) {
    let clip = ui.clip_rect();
    let line_height = galley.rows.first().map_or(font.size, |row| row.row.size.y);
    for (line, y) in logical_line_starts(galley) {
        let y = top + y;
        if y + line_height < clip.top() || y > clip.bottom() {
            continue;
        }
        ui.painter().text(
            egui::pos2(right, y),
            egui::Align2::RIGHT_TOP,
            line.to_string(),
            font.clone(),
            color,
        );
    }
}

/// Keywords/builtins plus identifiers already used in the document, filtered by
/// the typed prefix. Bounded and allocation-light enough for every keystroke.
fn completion_candidates(language: Option<&str>, text: &str, prefix: &str) -> Vec<String> {
    let mut candidates: Vec<String> = code_block::keywords(language)
        .iter()
        .filter(|word| word.len() > prefix.len() && word.starts_with(prefix))
        .map(|word| (*word).to_owned())
        .collect();
    let mut seen: HashSet<String> = candidates.iter().cloned().collect();
    for word in text.split(|ch: char| !is_identifier_char(ch)) {
        if word.len() > prefix.len() && word.starts_with(prefix) && seen.insert(word.to_owned()) {
            candidates.push(word.to_owned());
            if candidates.len() >= MAX_COMPLETIONS {
                break;
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    candidates.truncate(MAX_COMPLETIONS);
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_prefers_keywords_and_document_identifiers() {
        let candidates = completion_candidates(Some("rust"), "fn main() { let value = 1; }", "va");
        assert!(candidates.iter().any(|word| word == "value"));
        let candidates = completion_candidates(Some("rust"), "", "ma");
        assert!(candidates.iter().any(|word| word == "match"));
    }

    #[test]
    fn prefix_replacement_keeps_the_rest_of_the_text() {
        let mut doc = EditorDoc::new(Path::new("sample.rs"), "let va = 1;".into());
        doc.completion.range = 4..6;
        let index = doc.replace_prefix(&doc.completion.clone(), "value");
        assert_eq!(doc.text, "let value = 1;");
        assert_eq!(index, "let value".chars().count());
    }

    #[test]
    fn cursor_move_without_typing_dismisses_completion() {
        let mut doc = EditorDoc::new(Path::new("sample.rs"), "let value = 1;".into());
        doc.refresh_completion(7, true, Some("rust"));
        assert!(doc.completion.open, "typing a prefix opens the popup");
        doc.dismiss_completion_on_cursor_move(3);
        assert!(!doc.completion.open, "clicking elsewhere closes it");
    }

    fn render_code_galley(wrap: SoftWrap) -> std::sync::Arc<egui::Galley> {
        let ctx = egui::Context::default();
        let textures = std::collections::HashMap::new();
        let art = crate::Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::theme::Palette::new(false),
            textures: &textures,
        };
        let highlighter = CodeHighlighter::new();
        let mut doc = EditorDoc::new(
            Path::new("long.txt"),
            format!("{}\nsecond line", "x".repeat(300)),
        );
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 240.));
        let mut last = None;
        for _ in 0..2 {
            // The first frame measures the scroll area.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        &art,
                        Lang::Zh,
                        Path::new("long.txt"),
                        &mut doc,
                        EditorPaint {
                            highlighter: &highlighter,
                            theme: CodeTheme::default(),
                            font_size: 14.,
                            wrap,
                        },
                    );
                },
            );
            output.textures_delta.clear();
            last = Some(output);
        }
        last.expect("frame output")
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                    Some(text.galley.clone())
                }
                _ => None,
            })
            .expect("code galley")
    }

    /// Renders the same document at one pane width and returns the code
    /// galley. `show` is called repeatedly because the scroll area measures its
    /// viewport on the first frame.
    fn render_at_width(ctx: &egui::Context, doc: &mut EditorDoc, width: f32) -> egui::FullOutput {
        let textures = std::collections::HashMap::new();
        let art = crate::Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::theme::Palette::new(false),
            textures: &textures,
        };
        let highlighter = CodeHighlighter::new();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 240.));
        let mut last = None;
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        &art,
                        Lang::Zh,
                        Path::new("long.txt"),
                        doc,
                        EditorPaint {
                            highlighter: &highlighter,
                            theme: CodeTheme::default(),
                            font_size: 14.,
                            wrap: SoftWrap::Wrap,
                        },
                    );
                },
            );
            output.textures_delta.clear();
            last = Some(output);
        }
        last.expect("frame output")
    }

    fn code_galley(output: &egui::FullOutput) -> std::sync::Arc<egui::Galley> {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                    Some(text.galley.clone())
                }
                _ => None,
            })
            .expect("code galley")
    }

    #[test]
    fn soft_wrap_follows_pane_width_changes() {
        let ctx = egui::Context::default();
        let mut doc = EditorDoc::new(
            Path::new("long.txt"),
            format!("{}\nsecond line", "x".repeat(300)),
        );
        let wide = code_galley(&render_at_width(&ctx, &mut doc, 640.));
        let narrow = code_galley(&render_at_width(&ctx, &mut doc, 260.));
        let tiny = code_galley(&render_at_width(&ctx, &mut doc, 180.));
        assert!(
            narrow.size().x + 20. < wide.size().x,
            "the editor must rewrap when the pane narrows: wide={:?} narrow={:?}",
            wide.size(),
            narrow.size()
        );
        assert!(
            narrow.rows.len() > wide.rows.len(),
            "a narrower pane needs more visual rows: wide={} narrow={}",
            wide.rows.len(),
            narrow.rows.len()
        );
        assert!(
            tiny.size().x < 180.,
            "the editor must not demand more than the MIN_PANE width: {:?}",
            tiny.size()
        );
        assert!(
            tiny.rows.len() > narrow.rows.len(),
            "the minimum pane width still wraps: narrow={} tiny={}",
            narrow.rows.len(),
            tiny.rows.len()
        );
        // The galley must fill the pane, not sit in a narrow column with a
        // blank strip on the right. 180 minus gutter and frame padding.
        assert!(
            tiny.size().x > 100.,
            "wrapped text must use the pane width, not a clipped column: {:?}",
            tiny.size()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn line_numbers_stay_outside_the_edit_frame_as_the_pane_narrows() {
        let ctx = egui::Context::default();
        let mut doc = EditorDoc::new(
            Path::new("long.txt"),
            format!("{}\nsecond line", "x".repeat(32)),
        );
        for width in [640., crate::panes::MIN_PANE] {
            let output = render_at_width(&ctx, &mut doc, width);
            let find_text = |matches: fn(&str) -> bool| {
                output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if matches(text.galley.text()) => Some(text),
                    _ => None,
                })
            };
            let code = find_text(|text| text.starts_with("xxx")).expect("code galley");
            let frame = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.rect.contains(code.pos) => Some(rect.rect),
                    _ => None,
                })
                .min_by(|a, b| a.width().total_cmp(&b.width()))
                .expect("TextEdit frame");
            let starts = logical_line_starts(&code.galley);
            assert_eq!(starts.len(), 2);
            for (index, number) in [find_text(|text| text == "1"), find_text(|text| text == "2")]
                .into_iter()
                .enumerate()
            {
                let number = number.expect("logical line number");
                assert!(
                    number.visual_bounding_rect().right() < frame.left(),
                    "line number must stay left of the editor frame at width {width}: number={:?}, frame={frame:?}, code={:?}",
                    number.visual_bounding_rect(),
                    code.pos
                );
                assert!((number.pos.y - (code.pos.y + starts[index].1)).abs() <= 1.);
            }
            assert!(
                (width - frame.right()).abs() <= 1.,
                "frame must fill the remaining width: {frame:?}"
            );
        }
    }

    #[test]
    fn prefer_line_scrolls_horizontally_in_a_narrow_pane() {
        let ctx = egui::Context::default();
        let textures = std::collections::HashMap::new();
        let art = crate::Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::theme::Palette::new(false),
            textures: &textures,
        };
        let highlighter = CodeHighlighter::new();
        let mut doc = EditorDoc::new(Path::new("long.txt"), "x".repeat(400));
        let path = Path::new("long.txt");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 240.));
        let frame = |events: Vec<egui::Event>, doc: &mut EditorDoc| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    predicted_dt: 1. / 60.,
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        &art,
                        Lang::Zh,
                        path,
                        doc,
                        EditorPaint {
                            highlighter: &highlighter,
                            theme: CodeTheme::default(),
                            font_size: 14.,
                            wrap: SoftWrap::PreferLine,
                        },
                    );
                },
            )
        };
        let code_x = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                        Some(text.pos.x)
                    }
                    _ => None,
                })
                .expect("code galley")
        };
        let mut baseline = 0.;
        for _ in 0..3 {
            let mut output = frame(Vec::new(), &mut doc);
            baseline = code_x(&output);
            output.textures_delta.clear();
        }
        // Scroll right: without real horizontal overflow the galley stays put
        // and long lines remain hard-clipped at the pane edge.
        let mut max_shift: f32 = 0.;
        for _ in 0..12 {
            let events = vec![
                egui::Event::PointerMoved(screen.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(-400., 0.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Trackpad,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            let mut output = frame(events, &mut doc);
            max_shift = max_shift.max(baseline - code_x(&output));
            output.textures_delta.clear();
        }
        assert!(
            max_shift > 1.,
            "prefer-line must scroll horizontally in a narrow pane, shift={max_shift}"
        );
    }

    /// A pane dragged below the old 40-point title floor must not grow a blank
    /// band above the file name. The title stays on the first control row.
    #[test]
    fn narrow_pane_keeps_the_title_on_the_first_row() {
        let ctx = egui::Context::default();
        let mut doc = EditorDoc::new(
            Path::new("Tavily_Search.rhai"),
            "fn request(ctx) {\n}".into(),
        );
        let output = render_at_width(&ctx, &mut doc, 140.);
        let title = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.pos.y),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min);
        assert!(title.is_finite(), "title text");
        assert!(
            title < 48.,
            "narrowing the pane must not insert blank space above the title, y={title}"
        );
    }

    #[test]
    fn editor_toolbar_keeps_save_inside_a_minimum_width_pane() {
        let ctx = egui::Context::default();
        let mut doc = EditorDoc::new(Path::new("long.txt"), "fn main() {}\n".into());
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(180., 240.));
        let output = render_at_width(&ctx, &mut doc, 180.);
        let save = i18n::t(Lang::Zh, I18nKey::EditorSave);
        let rect = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == save => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("save button label");
        assert!(
            screen.contains_rect(rect),
            "save button must stay inside a 180-point pane: {rect:?}"
        );
    }

    #[test]
    fn wrap_modes_keep_the_gutter_on_logical_lines() {
        let prefer = render_code_galley(SoftWrap::PreferLine);
        assert_eq!(
            prefer.rows.len(),
            2,
            "prefer line must scroll horizontally instead of wrapping"
        );

        let wrapped = render_code_galley(SoftWrap::Wrap);
        assert!(
            wrapped.rows.len() > 2,
            "soft wrap must fold the long line into several visual rows"
        );
        let numbers: Vec<usize> = logical_line_starts(&wrapped)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        assert_eq!(
            numbers,
            vec![1, 2],
            "wrapped continuations must not receive line numbers"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn read_and_save_round_trip() {
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ziel-editor-roundtrip-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("main.rs");
        std::fs::write(&file, "fn main() {}\n").unwrap();
        let mut doc = read(&root, &file, Lang::Zh).expect("read text file");
        assert_eq!(doc.text, "fn main() {}\n");
        assert_eq!(doc.language_label, "rs");
        assert!(!doc.is_dirty());
        doc.text.push_str("// edited\n");
        assert!(doc.is_dirty());
        save(&file, &doc.text).expect("save text file");
        doc.mark_saved();
        assert!(!doc.is_dirty());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "fn main() {}\n// edited\n"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn binary_files_are_rejected_on_native() {
        let root = std::env::temp_dir();
        let binary = root.join("ziel-editor-binary.bin");
        std::fs::write(&binary, [0u8, 159, 146, 150]).unwrap();
        assert!(read(&root, &binary, Lang::Zh).is_err());
        let _ = std::fs::remove_file(&binary);
    }
}
