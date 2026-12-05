//! Markdown rendering with Mermaid fences.
//!
//! `egui_commonmark` has no hook for custom fenced blocks, so the source is cut
//! at ```mermaid fences: text runs go through the normal viewer and each diagram
//! is rasterized by [`MermaidCache`]. Models also like to wrap a whole answer in
//! a single ```` ```markdown ```` block; that envelope is removed so the inner
//! headings, tables and nested fences render instead of one giant code block.

use std::borrow::Cow;
use std::rc::Rc;

use eframe::egui::{self, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkScrollOptions, CommonMarkViewer};

use crate::{
    Art, code_block,
    code_block::CodeHighlighter,
    i18n::Lang,
    math::MathCache,
    mermaid::{MermaidCache, ShowOutcome},
    theme::CodeTheme,
};

/// The caches and palettes every rendered answer needs. Grouping them keeps the
/// conversation/pane signatures from growing one parameter per renderer.
pub(crate) struct MarkdownCaches<'a> {
    pub(crate) markdown: &'a mut CommonMarkCache,
    pub(crate) mermaid: &'a mut MermaidCache,
    pub(crate) math: &'a Rc<MathCache>,
    pub(crate) code: &'a Rc<CodeHighlighter>,
    pub(crate) code_theme: CodeTheme,
    /// Shared favicon textures/overlays for answer source icons.
    pub(crate) favicons: &'a mut crate::reply_meta::FaviconCache,
}

/// Renders flowing Markdown (AI answers and pair previews).
pub(crate) fn show(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    caches: &mut MarkdownCaches<'_>,
    source: &str,
) {
    let source = strip_markdown_envelope(source);
    render_blocks(ui, art, lang, caches, &source);
}

/// Renders an answer that is still being streamed. Everything before the last
/// unfinished block goes through the normal renderer; the open fence or display
/// formula is replaced by a quiet placeholder, so raw Markdown never flashes in
/// the view while the model is still writing it.
pub(crate) fn show_streaming(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    caches: &mut MarkdownCaches<'_>,
    source: &str,
) {
    let source = strip_streaming_envelope(source);
    let (complete, tail) = split_streaming(&source);
    render_blocks(ui, art, lang, caches, complete);
    if let Some(kind) = tail_kind(tail) {
        streaming_placeholder(ui, art, lang, kind);
    }
}

/// Renders Markdown in its own vertical scroll area (the Markdown file pane).
pub(crate) fn show_scrollable(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    caches: &mut MarkdownCaches<'_>,
    scroll_id: egui::Id,
    source: &str,
) {
    let source = strip_markdown_envelope(source);
    if !has_block_fence(&source) {
        // Keep the viewport cache for large ordinary documents.
        show_scrollable_with_math(ui, art, lang, caches, scroll_id, &source);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| render_blocks(ui, art, lang, caches, &source));
}

fn render_blocks(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    caches: &mut MarkdownCaches<'_>,
    source: &str,
) {
    for (index, segment) in split_fences(source).into_iter().enumerate() {
        // Each segment is rendered by its own `CommonMarkViewer` pass at the
        // same UI depth. The viewer derives table widget ids from the enclosing
        // `Ui::scope_id` plus a table counter that restarts at zero for every
        // pass, so two tables separated by a fence would mint the same
        // ScrollArea/Grid ids and egui would paint id-clash diagnostics over
        // the document. A per-segment id scope keeps those ids distinct.
        ui.push_id(("markdown-block", index), |ui| match segment {
            Segment::Text(text) => show_with_math(
                ui,
                art,
                lang,
                caches.math,
                caches.markdown,
                caches.code_theme,
                text,
            ),
            Segment::Mermaid(code) => {
                if let ShowOutcome::Failed = caches.mermaid.show(ui, art, lang, code) {
                    // The error label already explains the failure; keep the
                    // source visible so the author can fix it.
                    show_with_math(
                        ui,
                        art,
                        lang,
                        caches.math,
                        caches.markdown,
                        caches.code_theme,
                        &format!("```mermaid\n{code}\n```"),
                    );
                } else {
                    ui.add_space(4. * art.scale);
                }
            }
            Segment::Code { info, code } => {
                let highlight = caches.code.highlight(info, code);
                code_block::show(ui, art, caches.code_theme, lang, info, code, &highlight);
            }
        });
    }
}

fn show_with_math(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    math: &Rc<MathCache>,
    cache: &mut CommonMarkCache,
    code_theme: CodeTheme,
    text: &str,
) {
    if text.trim().is_empty() {
        return;
    }
    let width = ui.available_width().max(32.) as usize;
    let math = Rc::clone(math);
    let color = art.colors.ink;
    let muted = art.colors.muted;
    let render_math = move |ui: &mut Ui, tex: &str, inline: bool| {
        math.show(ui, color, muted, lang, tex, inline);
    };
    // Fences kept in the Markdown run (for example a code block inside a list
    // item) still follow the code block background and border. The scope keeps
    // the style change away from widgets outside this Markdown segment.
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals;
        visuals.extreme_bg_color = code_theme.background;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, code_theme.border);
        CommonMarkViewer::new()
            .max_image_width(Some(width))
            .render_math_fn(Some(&render_math))
            .show(ui, cache, text);
    });
}

fn show_scrollable_with_math(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    caches: &mut MarkdownCaches<'_>,
    scroll_id: egui::Id,
    text: &str,
) {
    let options = CommonMarkScrollOptions::default().viewport_cache(true);
    let math = Rc::clone(caches.math);
    let code_theme = caches.code_theme;
    let color = art.colors.ink;
    let muted = art.colors.muted;
    let render_math = move |ui: &mut Ui, tex: &str, inline: bool| {
        math.show(ui, color, muted, lang, tex, inline);
    };
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals;
        visuals.extreme_bg_color = code_theme.background;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, code_theme.border);
        CommonMarkViewer::new()
            .render_math_fn(Some(&render_math))
            .show_scrollable(scroll_id, ui, caches.markdown, &options, text);
    });
}

/// Mermaid fences that the viewer will render, with the same whole-answer
/// envelope stripping as [`show`]. Used for background warming.
pub(crate) fn mermaid_sources(source: &str) -> Vec<String> {
    let source = strip_markdown_envelope(source);
    split_fences(&source)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Mermaid(code) => Some(code.to_owned()),
            Segment::Text(_) | Segment::Code { .. } => None,
        })
        .collect()
}

fn has_block_fence(source: &str) -> bool {
    split_fences(source)
        .iter()
        .any(|segment| !matches!(segment, Segment::Text(_)))
}

/// Removes a ```` ```markdown ```` (or ```` ```md ````) envelope that spans the
/// whole answer. The closing fence is taken to be the last fence line rather
/// than the first one, because models commonly nest diagram fences that would
/// otherwise terminate the envelope early.
fn strip_markdown_envelope(source: &str) -> Cow<'_, str> {
    let mut current: Cow<'_, str> = Cow::Borrowed(source);
    for _ in 0..8 {
        let Some(inner) = single_markdown_fence(current.trim()) else {
            break;
        };
        current = Cow::Owned(inner.to_owned());
    }
    current
}

fn single_markdown_fence(text: &str) -> Option<&str> {
    let first_end = text.find('\n')?;
    let (marker, run, info) = fence_line(&text[..first_end])?;
    if !matches!(
        info.split_whitespace()
            .next()?
            .to_ascii_lowercase()
            .as_str(),
        "markdown" | "md"
    ) {
        return None;
    }
    let rest = &text[first_end + 1..];
    let last_start = rest.rfind('\n').map_or(0, |index| index + 1);
    let (close_marker, close_run, close_info) = fence_line(&rest[last_start..])?;
    if close_marker != marker || close_run < run || !close_info.is_empty() {
        return None;
    }
    Some(rest[..last_start].trim_matches(['\r', '\n']))
}

/// Splits a partially streamed answer at the start of its last incomplete block
/// (a fenced code/diagram or an open `$$` formula). Returns `(complete, open)`;
/// `open` is empty when every block is closed.
fn split_streaming(source: &str) -> (&str, &str) {
    match streaming_tail_start(source) {
        Some(start) => source.split_at(start),
        None => (source, ""),
    }
}

fn streaming_tail_start(source: &str) -> Option<usize> {
    struct OpenFence {
        marker: u8,
        run: usize,
        start: usize,
    }

    let mut fence: Option<OpenFence> = None;
    let mut math_start: Option<usize> = None;
    for (start, end) in line_spans(source) {
        let line = &source[start..end];
        if let Some(open) = &fence {
            let closes = matches!(
                fence_line(line),
                Some((marker, run, info))
                    if marker == open.marker && run >= open.run && info.is_empty()
            );
            if closes {
                fence = None;
            }
            continue;
        }
        if math_start.is_some() {
            scan_dollar_delims(line, start, &mut math_start);
            continue;
        }
        if let Some((marker, run, _info)) = fence_line(line) {
            fence = Some(OpenFence { marker, run, start });
            continue;
        }
        scan_dollar_delims(line, start, &mut math_start);
    }
    // An unclosed fence always wins over a loose `$$` inside it: the whole
    // fenced block is the unfinished part.
    if let Some(open) = fence {
        return Some(open.start);
    }
    math_start
}

/// Tracks `$$` display-math delimiters on one line, skipping escaped dollars
/// and inline code spans. An odd number of delimiters means the block is still
/// being generated.
fn scan_dollar_delims(line: &str, offset: usize, open: &mut Option<usize>) {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => {
                index += 1;
                if let Some(ch) = line.get(index..).and_then(|rest| rest.chars().next()) {
                    index += ch.len_utf8();
                }
            }
            b'`' => {
                let run = bytes[index..].iter().take_while(|b| **b == b'`').count();
                let mut cursor = index + run;
                let mut close = None;
                while cursor < bytes.len() {
                    if bytes[cursor] == b'`' {
                        let len = bytes[cursor..].iter().take_while(|b| **b == b'`').count();
                        if len == run {
                            close = Some(cursor + len);
                            break;
                        }
                        cursor += len;
                    } else {
                        cursor += 1;
                    }
                }
                // An unclosed code span cannot contain a delimiter that the
                // Markdown parser would see, so skip the rest of the line.
                index = close.unwrap_or(bytes.len());
            }
            b'$' if bytes.get(index + 1) == Some(&b'$') => {
                *open = if open.is_some() {
                    None
                } else {
                    Some(offset + index)
                };
                index += 2;
            }
            _ => {
                index += line[index..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
}

/// Removes an AI answer's outer ```` ```markdown ```` fence while it is still
/// being generated. A static document keeps an unclosed fence as a code block,
/// but a streaming answer must show the inner Markdown instead of one growing
/// code block. Nested fences (for example Mermaid diagrams) stay in the content.
fn strip_streaming_envelope(source: &str) -> Cow<'_, str> {
    let mut current: Cow<'_, str> = Cow::Borrowed(source);
    for _ in 0..8 {
        let Some(inner) = envelope_inner(current.trim()) else {
            break;
        };
        current = Cow::Owned(inner.to_owned());
    }
    current
}

/// Returns the content inside a whole-answer ```` ```markdown ```` envelope,
/// whether or not the closing fence has arrived yet. Unlike
/// [`single_markdown_fence`], this scan tracks nested fences, so the close of a
/// diagram inside the answer is not mistaken for the end of the envelope while
/// the answer is incomplete.
fn envelope_inner(text: &str) -> Option<&str> {
    let first_end = text.find('\n')?;
    let (marker, run, info) = fence_line(&text[..first_end])?;
    if !matches!(
        info.split_whitespace()
            .next()?
            .to_ascii_lowercase()
            .as_str(),
        "markdown" | "md"
    ) {
        return None;
    }
    let rest = &text[first_end + 1..];
    let mut nested: Vec<(u8, usize)> = Vec::new();
    for (start, end) in line_spans(rest) {
        let Some((line_marker, line_run, line_info)) = fence_line(&rest[start..end]) else {
            continue;
        };
        if let Some(&(open_marker, open_run)) = nested.last() {
            if line_info.is_empty() && line_marker == open_marker && line_run >= open_run {
                nested.pop();
            }
            continue;
        }
        if !line_info.is_empty() {
            nested.push((line_marker, line_run));
            continue;
        }
        if rest[end..].trim().is_empty() && line_marker == marker && line_run >= run {
            return Some(rest[..start].trim_matches(['\r', '\n']));
        }
        // A bare fence that is not the last line opens an (empty-info) code
        // block. Treating it as nested keeps trailing content visible instead of
        // ending the envelope in the middle of the answer.
        nested.push((line_marker, line_run));
    }
    Some(rest.trim_matches(['\r', '\n']))
}

/// What kind of block is still open at the end of a streamed answer.
enum TailKind<'a> {
    Code(&'a str),
    Mermaid,
    Math,
}

fn tail_kind(tail: &str) -> Option<TailKind<'_>> {
    if tail.starts_with("$$") {
        return Some(TailKind::Math);
    }
    let first_end = tail.find('\n').unwrap_or(tail.len());
    let (_, _, info) = fence_line(&tail[..first_end])?;
    if info
        .split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("mermaid"))
    {
        Some(TailKind::Mermaid)
    } else {
        Some(TailKind::Code(info))
    }
}

fn streaming_placeholder(ui: &mut Ui, art: &Art<'_>, lang: Lang, kind: TailKind<'_>) {
    use crate::i18n::{self, Key};

    let label = match kind {
        TailKind::Math => i18n::t(lang, Key::StreamingMath).to_owned(),
        TailKind::Mermaid => i18n::t(lang, Key::StreamingMermaid).to_owned(),
        TailKind::Code("") => i18n::t(lang, Key::StreamingCode).to_owned(),
        TailKind::Code(info) => format!("{} · {info}", i18n::t(lang, Key::StreamingCode)),
    };
    ui.add_space(2. * art.scale);
    egui::Frame::NONE
        .fill(art.colors.divider)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(label)
                    .small()
                    .color(art.colors.muted)
                    .italics(),
            );
        });
    ui.add_space(2. * art.scale);
}

/// One fenced block worth of Markdown: pass-through text, diagram source or a
/// code block that the app colors itself.
#[derive(Debug, PartialEq)]
enum Segment<'a> {
    Text(&'a str),
    Mermaid(&'a str),
    Code { info: &'a str, code: &'a str },
}

fn split_fences(source: &str) -> Vec<Segment<'_>> {
    let spans = line_spans(source);
    let mut segments = Vec::new();
    let mut text_start = 0;
    let mut index = 0;
    while index < spans.len() {
        let (line_start, line_end) = spans[index];
        let line = &source[line_start..line_end];
        let Some((marker, run, info)) = fence_line(line) else {
            index += 1;
            continue;
        };
        let mermaid = info
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("mermaid"));
        let indent = line.len() - line.trim_start_matches(' ').len();
        let Some((close_start, close_end, next)) =
            closing_fence(source, &spans, index + 1, marker, run)
        else {
            // An unclosed fence is still being streamed (or is just a code
            // block); leave it to the Markdown viewer.
            break;
        };
        if !mermaid && indent > 0 {
            // A fence indented under a list item is part of that item. Pulling
            // it out would restart the list, so keep it in the Markdown run
            // and let CommonMark render it in place.
            index = next;
            continue;
        }
        if text_start < line_start {
            segments.push(Segment::Text(&source[text_start..line_start]));
        }
        let code = &source[line_end..close_start];
        if mermaid {
            segments.push(Segment::Mermaid(code));
        } else {
            segments.push(Segment::Code { info, code });
        }
        text_start = close_end;
        index = next;
    }
    if text_start < source.len() {
        segments.push(Segment::Text(&source[text_start..]));
    }
    segments
}

/// Returns the closing fence's byte range and the index of the line after it.
fn closing_fence(
    source: &str,
    spans: &[(usize, usize)],
    from: usize,
    marker: u8,
    run: usize,
) -> Option<(usize, usize, usize)> {
    for (index, &(start, end)) in spans.iter().enumerate().skip(from) {
        if let Some((close_marker, close_run, info)) = fence_line(&source[start..end])
            && close_marker == marker
            && close_run >= run
            && info.is_empty()
        {
            return Some((start, end, index + 1));
        }
    }
    None
}

fn line_spans(source: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            spans.push((start, index + 1));
            start = index + 1;
        }
    }
    if start < source.len() {
        spans.push((start, source.len()));
    }
    spans
}

/// Parses a fence line into its marker byte, run length and info string.
fn fence_line(line: &str) -> Option<(u8, usize, &str)> {
    let line = line.trim_end_matches(['\r', '\n']);
    let line = line.trim_end_matches([' ', '\t']);
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let marker = *rest.as_bytes().first()?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let run = rest.bytes().take_while(|byte| *byte == marker).count();
    if run < 3 {
        return None;
    }
    let info = rest[run..].trim();
    if marker == b'`' && info.contains('`') {
        return None;
    }
    Some((marker, run, info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn selecting_markdown_does_not_copy_layout_whitespace() {
        let ctx = egui::Context::default();
        let mut cache = egui_commonmark::CommonMarkCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.));
        let source = "第一段第一行\n第一段第二行\n\n- 第一项\n  - 子项\n- 第二项\n\n最后一段";
        let mut render = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui_commonmark::CommonMarkViewer::new().show(ui, &mut cache, source);
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(Vec::new());
        let rects: Vec<egui::Rect> = first
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .collect();
        let start = rects.first().expect("markdown text is painted").left_top();
        let end = rects
            .last()
            .expect("markdown text is painted")
            .right_bottom();
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(start)]);
        render(vec![press(start, true)]);
        render(vec![egui::Event::PointerMoved(end)]);
        render(vec![press(end, false)]);
        let copied = render(vec![egui::Event::Copy]);
        let text = copied
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("dragging across Markdown copies the selection");
        assert!(
            !text
                .lines()
                .any(|line| line.starts_with(' ') || line.ends_with(' ')),
            "selection copied layout whitespace: {text:?}"
        );
        assert!(
            !text.contains("\n\n\n"),
            "selection copied extra layout newlines: {text:?}"
        );
        assert!(text.contains("第一段第一行"), "{text:?}");
        assert!(text.contains("最后一段"), "{text:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn math_callback_receives_inline_and_display_but_not_code() {
        let ctx = egui::Context::default();
        let calls = Rc::new(RefCell::new(Vec::<bool>::new()));
        let recorded = Rc::clone(&calls);
        let render_math = move |ui: &mut Ui, _tex: &str, inline: bool| {
            recorded.borrow_mut().push(inline);
            ui.label(if inline { "inline" } else { "display" });
        };
        let mut cache = egui_commonmark::CommonMarkCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480., 320.));
        let mut render = |source: &str| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    egui_commonmark::CommonMarkViewer::new()
                        .render_math_fn(Some(&render_math))
                        .show(ui, &mut cache, source);
                },
            );
            output.textures_delta.clear();
        };
        render("a $x$ b\n\n$$y$$");
        assert_eq!(&*calls.borrow(), &[true, false]);

        calls.borrow_mut().clear();
        render("```\n$x$\n```");
        assert!(calls.borrow().is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn whole_markdown_envelope_is_removed() {
        let source = "```markdown\n# Title\n\n| a | b |\n|---|---|\n| 1 | 2 |\n```";
        assert_eq!(
            strip_markdown_envelope(source),
            "# Title\n\n| a | b |\n|---|---|\n| 1 | 2 |"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn double_envelope_is_removed_recursively() {
        let source = "```md\n```markdown\n# Hi\n```\n```";
        assert_eq!(strip_markdown_envelope(source), "# Hi");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn envelope_with_nested_mermaid_keeps_the_diagram() {
        let source = "```markdown\n# Plan\n\n```mermaid\ngraph TD\nA-->B\n```\n\nDone\n```";
        let inner = strip_markdown_envelope(source);
        assert!(inner.contains("```mermaid"));
        let segments = split_fences(&inner);
        assert_eq!(
            segments,
            vec![
                Segment::Text("# Plan\n\n"),
                Segment::Mermaid("graph TD\nA-->B\n"),
                Segment::Text("\nDone"),
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ordinary_fences_become_code_blocks() {
        let source = "Intro\n\n```rust\nfn main() {}\n```\n\nAfter\n";
        assert_eq!(
            split_fences(source),
            vec![
                Segment::Text("Intro\n\n"),
                Segment::Code {
                    info: "rust",
                    code: "fn main() {}\n",
                },
                Segment::Text("\nAfter\n"),
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn indented_code_stays_in_its_list_item() {
        let source = "1. Step\n   ```rust\n   let x = 1;\n   ```\n2. Next\n";
        assert_eq!(split_fences(source), vec![Segment::Text(source)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mermaid_quoted_inside_a_fence_is_code() {
        let source = "````markdown\n```mermaid\ngraph TD\nA-->B\n```\n````\n";
        assert_eq!(
            split_fences(source),
            vec![Segment::Code {
                info: "markdown",
                code: "```mermaid\ngraph TD\nA-->B\n```\n",
            }]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unclosed_mermaid_fence_stays_text_while_streaming() {
        let source = "Intro\n\n```mermaid\ngraph TD\nA-->B\n";
        assert_eq!(split_fences(source), vec![Segment::Text(source)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn longer_fence_delimits_a_nested_shorter_one() {
        let source = "````mermaid\ngraph TD\nA-->B\n````\n";
        assert_eq!(
            split_fences(source),
            vec![Segment::Mermaid("graph TD\nA-->B\n")]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unclosed_fences_become_the_streaming_tail() {
        for (source, complete) in [
            ("Intro\n\n```mermaid\ngraph TD\nA-->B\n", "Intro\n\n"),
            ("Intro\n\n```rust\nfn main() {\n", "Intro\n\n"),
            ("```\ncode\n", ""),
        ] {
            assert_eq!(
                split_streaming(source),
                (complete, &source[complete.len()..])
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn closed_fence_is_rendered_in_place() {
        let source = "Intro\n\n```mermaid\ngraph TD\nA-->B\n```\n\nAfter\n";
        assert_eq!(split_streaming(source), (source, ""));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unclosed_display_math_is_deferred() {
        assert_eq!(
            split_streaming("Before\n\n$$\\frac{1}{2}"),
            ("Before\n\n", "$$\\frac{1}{2}")
        );
        assert_eq!(split_streaming("$$"), ("", "$$"));
        assert_eq!(
            split_streaming("Before\n\n$$\\frac{1}{2}$$\n"),
            ("Before\n\n$$\\frac{1}{2}$$\n", "")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stray_dollars_and_code_spans_are_not_display_math() {
        for source in [
            "It costs $20 and $30.\n",
            "Use `$$` literally.\n",
            "```\n$$\n```\n",
        ] {
            assert_eq!(split_streaming(source), (source, ""), "{source:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn streaming_envelope_is_stripped_before_it_closes() {
        assert_eq!(
            strip_streaming_envelope("```markdown\n# Title\n\nBody"),
            "# Title\n\nBody"
        );
        assert_eq!(
            strip_streaming_envelope("```markdown\n# Title\n```"),
            "# Title"
        );
        assert_eq!(
            strip_streaming_envelope("```md\n```markdown\n# Deep\n"),
            "# Deep"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn nested_diagram_close_does_not_end_the_streaming_envelope() {
        let source = "```markdown\n# Plan\n\n```mermaid\ngraph TD\nA-->B\n```\n";
        let inner = strip_streaming_envelope(source);
        assert_eq!(inner, "# Plan\n\n```mermaid\ngraph TD\nA-->B\n```");
        assert_eq!(split_streaming(&inner).1, "");

        let partial = "```markdown\n# Plan\n\n```mermaid\ngraph TD\n";
        let stripped = strip_streaming_envelope(partial);
        let (complete, tail) = split_streaming(&stripped);
        assert_eq!(complete, "# Plan\n\n");
        assert!(tail.starts_with("```mermaid"));
    }

    /// A document with two tables separated by a fence runs the commonmark
    /// viewer twice at the same UI depth. The crate derives table widget ids
    /// from the enclosing `scope_id` and a counter that restarts at zero for
    /// every viewer, so both passes mint the same ScrollArea/Grid id and egui
    /// paints its red id-clash diagnostics over the page. Each segment must
    /// therefore get its own id scope.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tables_in_different_fenced_segments_do_not_clash() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(760., 1600.));
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let mut cache = CommonMarkCache::default();
        let mut mermaid = MermaidCache::default();
        let math = Rc::new(MathCache::default());
        let code = Rc::new(CodeHighlighter::new());
        let mut texts = Vec::new();
        // The first frame measures the scroll area, so clash diagnostics and
        // table cells can only be observed on the second frame.
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let mut favicons = crate::reply_meta::FaviconCache::default();
                    let mut caches = MarkdownCaches {
                        markdown: &mut cache,
                        mermaid: &mut mermaid,
                        math: &math,
                        code: &code,
                        code_theme: Default::default(),
                        favicons: &mut favicons,
                    };
                    let scroll_id = ui.make_persistent_id("guide-scroll");
                    show_scrollable(
                        ui,
                        &art,
                        Lang::Zh,
                        &mut caches,
                        scroll_id,
                        crate::websearch::ADAPTER_GUIDE,
                    );
                },
            );
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
        }
        assert!(
            !texts
                .iter()
                .any(|text| text.contains("use of") || text.contains("ID clashes")),
            "the guide must not paint egui id-clash diagnostics: {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "api_key"),
            "the ctx table should render: {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "parse_json(text)"),
            "the host-function table should render: {texts:?}"
        );
    }
}
