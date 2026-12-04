//! Code blocks rendered from fenced Markdown.
//!
//! The surrounding Markdown still comes from `egui_commonmark`, but fences are
//! cut out so the app can color them from [`CodeTheme`] and from LSP semantic
//! tokens. LSP spans arrive asynchronously; until then (or when no server is
//! available) a small built-in lexer supplies the same roles.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, TextEdit,
    TextStyle, Ui, Vec2,
};

use crate::{
    Art,
    i18n::{self, Key, Lang},
    icons::{self, Icon},
    theme::{CodeRole, CodeTheme},
};

/// One colored byte range inside a code block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) range: Range<usize>,
    pub(crate) role: CodeRole,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Highlight {
    pub(crate) spans: Vec<Span>,
}

impl Highlight {
    pub(crate) fn lexical(language: Option<&str>, code: &str) -> Self {
        Self {
            spans: lexical_spans(language, code),
        }
    }
}

const CACHE_CAP: usize = 64;

#[derive(Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    language: String,
    hash: u64,
    len: usize,
}

#[derive(Default)]
struct CacheInner {
    entries: HashMap<CacheKey, Highlight>,
    order: VecDeque<CacheKey>,
}

/// Bounded lexical-token cache. Code blocks are highlighted in-process, with
/// no language server, no child processes and no extra resident threads.
#[derive(Default)]
pub(crate) struct CodeHighlighter {
    inner: RefCell<CacheInner>,
}

impl CodeHighlighter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn highlight(&self, info: &str, code: &str) -> Highlight {
        let Some(language) = language_id(info) else {
            return Highlight::lexical(None, code);
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        code.hash(&mut hasher);
        let key = CacheKey {
            language: language.clone(),
            hash: hasher.finish(),
            len: code.len(),
        };
        if let Some(hit) = self.inner.borrow_mut().entries.get(&key).cloned() {
            return hit;
        }
        let highlight = Highlight::lexical(Some(&language), code);
        let mut inner = self.inner.borrow_mut();
        inner.entries.insert(key.clone(), highlight.clone());
        inner.order.retain(|known| known != &key);
        inner.order.push_back(key);
        while inner.order.len() > CACHE_CAP {
            if let Some(old) = inner.order.pop_front() {
                inner.entries.remove(&old);
            }
        }
        highlight
    }
}

/// Canonical LSP language id for a fence info string. Aliases keep Python and
/// shell blocks working with servers that expect `python` / `shellscript`.
pub(crate) fn language_id(info: &str) -> Option<String> {
    let word = info
        .split(|c: char| c.is_whitespace() || c == ',')
        .next()?
        .trim();
    if word.is_empty() {
        return None;
    }
    Some(match word.to_ascii_lowercase().as_str() {
        "rs" | "rust" => "rust".into(),
        "py" | "python" | "python3" => "python".into(),
        "bash" | "sh" | "shell" | "shellscript" | "zsh" => "shellscript".into(),
        other => other.into(),
    })
}

pub(crate) fn display_language(info: &str) -> &str {
    let word = info
        .split(|c: char| c.is_whitespace() || c == ',')
        .next()
        .unwrap_or("");
    if word.is_empty() { "text" } else { word }
}

/// Renders one fenced block with the user's code theme. The caller owns the
/// surrounding id scope so copy feedback and selection survive frames.
pub(crate) fn show(
    ui: &mut Ui,
    art: &Art<'_>,
    theme: CodeTheme,
    lang: Lang,
    info: &str,
    code: &str,
    highlight: &Highlight,
) {
    let code = code.strip_suffix('\n').unwrap_or(code);
    let padding = egui::Margin::symmetric(
        (10. * art.scale).round() as i8,
        (7. * art.scale).round() as i8,
    );
    ui.add_space(4. * art.scale);
    egui::Frame::NONE
        .fill(theme.background)
        .stroke(Stroke::new((1.5 * art.scale).max(1.0), theme.border))
        .corner_radius(CornerRadius::same((6. * art.scale).round() as u8))
        .inner_margin(padding)
        .show(ui, |ui| {
            let max_width = ui.available_width().max(64. * art.scale);
            ui.set_width(max_width);
            ui.horizontal(|ui| {
                let language = display_language(info);
                ui.label(
                    RichText::new(language.to_uppercase())
                        .small()
                        .color(theme.comment),
                )
                .on_hover_text(i18n::t(lang, Key::CodeHighlightLexical));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    copy_button(ui, art, theme, lang, code);
                });
            });
            let font = TextStyle::Monospace.resolve(ui.style());
            let job = layout_job(code, &highlight.spans, theme, font.clone(), max_width);
            let mut layouter = |ui: &Ui, _text: &dyn egui::TextBuffer, wrap_width: f32| {
                let mut job = job.clone();
                job.wrap.max_width = wrap_width;
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let mut text = code;
            ui.scope(|ui| {
                ui.style_mut().visuals.selection.bg_fill = theme.selection;
                ui.style_mut().visuals.selection.stroke = Stroke::new(1., theme.text);
                ui.style_mut().visuals.text_cursor.stroke.color = theme.text;
                ui.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
                let edit = TextEdit::multiline(&mut text)
                    .frame(egui::Frame::NONE)
                    .desired_width(max_width)
                    .desired_rows(1)
                    .layouter(&mut layouter);
                let response = ui.add(edit);
                let response = response.accessible_name(i18n::t(lang, Key::A11yCodeBlock));
                crate::clipboard::edit_menu(&response, art.scale);
            });
        });
    ui.add_space(4. * art.scale);
}

fn copy_button(ui: &mut Ui, art: &Art<'_>, theme: CodeTheme, lang: Lang, code: &str) {
    let size = Vec2::splat(18. * art.scale);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let copied_at_id = response.id.with("copied-at");
    let now = ui.input(|input| input.time);
    let copied_at = ui.memory(|memory| memory.data.get_temp::<f64>(copied_at_id));
    let copied = copied_at.is_some_and(|at| now - at < 1.2);
    if let Some(at) = copied_at
        && copied
    {
        let left = (1.2 - (now - at)).max(0.02);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    let icon = if copied { Icon::Check } else { Icon::Copy };
    let color = if response.hovered() {
        theme.text
    } else {
        theme.comment
    };
    let texture = themed_icon(ui.ctx(), icon, color);
    let glyph = rect.shrink(rect.width() * 0.12);
    ui.painter().image(
        texture.id(),
        glyph,
        Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
        Color32::WHITE,
    );
    if response.hovered() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }
    if response.clicked() {
        ui.ctx().copy_text(code.to_owned());
        ui.memory_mut(|memory| memory.data.insert_temp(copied_at_id, now));
    }
    let copy_label = if copied {
        i18n::t(lang, Key::CodeCopied)
    } else {
        i18n::t(lang, Key::CopyCode)
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, copy_label));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(copy_label);
}

fn themed_icon(ctx: &egui::Context, icon: Icon, color: Color32) -> egui::TextureHandle {
    let id = egui::Id::unique(("ziel-code-icon", icon.to_string(), color.to_array()));
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    // Loading a texture borrows the same context data, so never do it inside
    // `data_mut`: that would deadlock on the context RwLock.
    let texture = icons::texture(ctx, icon, color);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

/// Builds the colored layout job for one block. Public for tests: the section
/// colors are what the settings preview and rendered blocks share.
pub(crate) fn layout_job(
    code: &str,
    spans: &[Span],
    theme: CodeTheme,
    font: FontId,
    max_width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut cursor = 0;
    for span in spans {
        let start = span.range.start.max(cursor);
        let end = span.range.end.min(code.len());
        if start >= end || !code.is_char_boundary(start) || !code.is_char_boundary(end) {
            continue;
        }
        if start > cursor {
            job.append(
                &code[cursor..start],
                0.0,
                text_format(font.clone(), theme.text),
            );
        }
        job.append(
            &code[start..end],
            0.0,
            text_format(font.clone(), theme.color(span.role)),
        );
        cursor = end;
    }
    if cursor < code.len() {
        job.append(&code[cursor..], 0.0, text_format(font, theme.text));
    }
    job.wrap.max_width = max_width;
    job.wrap.break_anywhere = true;
    job
}

fn text_format(font: FontId, color: Color32) -> egui::TextFormat {
    egui::TextFormat {
        font_id: font,
        color,
        ..Default::default()
    }
}

/// Lexical colors used on Web, before an LSP answers, and when no server is
/// installed. Byte ranges always land on UTF-8 boundaries.
pub(crate) fn lexical_spans(language: Option<&str>, code: &str) -> Vec<Span> {
    match language {
        Some("rust") => rust_spans(code),
        Some("python") => python_spans(code),
        Some("shellscript") => bash_spans(code),
        Some("rhai") => rhai_spans(code),
        _ => Vec::new(),
    }
}

struct Lexer<'a> {
    code: &'a str,
    pos: usize,
    spans: Vec<Span>,
}

impl<'a> Lexer<'a> {
    fn new(code: &'a str) -> Self {
        Self {
            code,
            pos: 0,
            spans: Vec::new(),
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.code.len()
    }

    fn rest(&self) -> &'a str {
        &self.code[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn take_while(&mut self, test: impl Fn(char) -> bool) {
        while let Some(ch) = self.peek() {
            if !test(ch) {
                break;
            }
            self.bump();
        }
    }

    fn starts_with(&self, text: &str) -> bool {
        self.rest().starts_with(text)
    }

    fn push(&mut self, start: usize, role: CodeRole) {
        if start < self.pos {
            self.spans.push(Span {
                range: start..self.pos,
                role,
            });
        }
    }

    /// Consumes to the end of the current line (the newline stays with the gap).
    fn line_end(&mut self) -> usize {
        if let Some(offset) = self.rest().find('\n') {
            self.pos += offset;
        } else {
            self.pos = self.code.len();
        }
        self.pos
    }
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

fn eat_ident<'a>(lexer: &mut Lexer<'a>) -> Option<&'a str> {
    if !lexer.peek().is_some_and(is_ident_start) {
        return None;
    }
    let start = lexer.pos;
    lexer.take_while(is_ident_continue);
    lexer.code.get(start..lexer.pos)
}

fn next_nonspace(lexer: &Lexer<'_>) -> Option<char> {
    lexer.rest().chars().find(|ch| !ch.is_whitespace())
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "yield",
];
const RUST_TYPES: &[&str] = &[
    "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16",
    "u32", "u64", "u128", "usize", "String", "Vec", "Option", "Result", "Box",
];

const RHAI_KEYWORDS: &[&str] = &[
    "as", "break", "catch", "const", "continue", "do", "else", "export", "false", "fn", "for",
    "if", "import", "in", "let", "loop", "private", "return", "switch", "this", "throw", "true",
    "try", "until", "while",
];

/// Completion words for a canonical language id. Types and builtins stay out
/// of the list on purpose; identifiers already in the document supply those.
pub(crate) fn keywords(language: Option<&str>) -> &'static [&'static str] {
    match language {
        Some("rust") => RUST_KEYWORDS,
        Some("python") => PYTHON_KEYWORDS,
        Some("shellscript") => BASH_KEYWORDS,
        Some("rhai") => RHAI_KEYWORDS,
        _ => &[],
    }
}

/// Used for both `.rhai` editors and Markdown fences. It only tokenizes the
/// buffer, including incomplete input; it never runs scripts or starts an LSP.
fn rhai_spans(code: &str) -> Vec<Span> {
    let mut lexer = Lexer::new(code);
    let mut after_fn = false;
    while !lexer.eof() {
        let start = lexer.pos;
        if lexer.starts_with("//") {
            lexer.line_end();
            lexer.push(start, CodeRole::Comment);
        } else if lexer.starts_with("/*") {
            lexer.pos += 2;
            let mut depth = 1;
            while depth > 0 && !lexer.eof() {
                if lexer.starts_with("/*") {
                    depth += 1;
                    lexer.pos += 2;
                } else if lexer.starts_with("*/") {
                    depth -= 1;
                    lexer.pos += 2;
                } else {
                    lexer.bump();
                }
            }
            lexer.push(start, CodeRole::Comment);
        } else if let Some(quote @ ('"' | '\'')) = lexer.peek() {
            lexer.bump();
            while let Some(ch) = lexer.bump() {
                if ch == '\\' {
                    lexer.bump();
                } else if ch == quote {
                    break;
                }
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek() == Some('`') {
            lexer.bump();
            if let Some(offset) = lexer.rest().find('`') {
                lexer.pos += offset + 1;
            } else {
                lexer.pos = code.len();
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lexer.take_while(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | 'x' | 'o' | 'b')
            });
            lexer.push(start, CodeRole::Number);
        } else if lexer.peek().is_some_and(is_ident_start) {
            let Some(word) = eat_ident(&mut lexer) else {
                continue;
            };
            let role = if RHAI_KEYWORDS.contains(&word) {
                after_fn = word == "fn";
                CodeRole::Keyword
            } else if after_fn {
                after_fn = false;
                CodeRole::Function
            } else if matches!(next_nonspace(&lexer), Some('(')) {
                CodeRole::Function
            } else {
                CodeRole::Text
            };
            if role != CodeRole::Text {
                lexer.push(start, role);
            }
        } else if lexer
            .peek()
            .is_some_and(|ch| "=+-*/%<>!&|^~?:.".contains(ch))
        {
            lexer.bump();
            lexer.push(start, CodeRole::Operator);
        } else {
            lexer.bump();
        }
    }
    lexer.spans
}

fn rust_spans(code: &str) -> Vec<Span> {
    let mut lexer = Lexer::new(code);
    while !lexer.eof() {
        let start = lexer.pos;
        if lexer.starts_with("//") {
            lexer.line_end();
            lexer.push(start, CodeRole::Comment);
        } else if lexer.starts_with("/*") {
            let mut depth = 0usize;
            while !lexer.eof() {
                if lexer.starts_with("/*") {
                    depth += 1;
                    lexer.pos += 2;
                } else if lexer.starts_with("*/") {
                    depth = depth.saturating_sub(1);
                    lexer.pos += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    lexer.bump();
                }
            }
            lexer.push(start, CodeRole::Comment);
        } else if lexer.starts_with("#[") {
            let mut depth = 0usize;
            while let Some(ch) = lexer.bump() {
                match ch {
                    '[' => depth += 1,
                    ']' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                    '\n' => break,
                    _ => {}
                }
            }
            lexer.push(start, CodeRole::Decorator);
        } else if rust_raw_string_start(&lexer) {
            let hashes = lexer.rest()[1..]
                .chars()
                .take_while(|ch| *ch == '#')
                .count();
            lexer.pos += 1 + hashes + 1; // r + #s + quote
            let close = format!("\"{}", "#".repeat(hashes));
            if let Some(offset) = lexer.rest().find(&close) {
                lexer.pos += offset + close.len();
            } else {
                lexer.pos = lexer.code.len();
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek() == Some('"') || lexer.starts_with("b\"") || lexer.starts_with("br\"")
        {
            if lexer.peek() != Some('"') {
                lexer.pos += if lexer.starts_with("br\"") { 2 } else { 1 };
            }
            lexer.bump();
            while let Some(ch) = lexer.bump() {
                if ch == '\\' {
                    lexer.bump();
                } else if ch == '"' || ch == '\n' {
                    break;
                }
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek() == Some('\'') {
            let after = lexer.rest().as_bytes().get(1).copied();
            let literal = matches!(after, Some(b'\\'))
                || (after.is_some_and(|byte| byte != b'\n')
                    && lexer
                        .rest()
                        .chars()
                        .nth(2)
                        .is_some_and(|third| third == '\''));
            lexer.bump();
            if literal {
                while let Some(ch) = lexer.bump() {
                    if ch == '\\' {
                        lexer.bump();
                    } else if ch == '\'' || ch == '\n' {
                        break;
                    }
                }
                lexer.push(start, CodeRole::String);
            } else {
                eat_ident(&mut lexer);
                lexer.push(start, CodeRole::Type);
            }
        } else if lexer.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lexer.take_while(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | 'x' | 'o' | 'b')
            });
            lexer.push(start, CodeRole::Number);
        } else if lexer.peek().is_some_and(is_ident_start) {
            let Some(word) = eat_ident(&mut lexer) else {
                continue;
            };
            let role = if RUST_KEYWORDS.contains(&word) {
                CodeRole::Keyword
            } else if RUST_TYPES.contains(&word)
                || word.chars().next().is_some_and(char::is_uppercase)
            {
                CodeRole::Type
            } else if matches!(next_nonspace(&lexer), Some('(' | '!')) {
                CodeRole::Function
            } else {
                CodeRole::Text
            };
            if role != CodeRole::Text {
                lexer.push(start, role);
            }
        } else if lexer
            .peek()
            .is_some_and(|ch| "=+-*/%<>!&|^~?:".contains(ch))
        {
            lexer.bump();
            lexer.push(start, CodeRole::Operator);
        } else {
            lexer.bump();
        }
    }
    lexer.spans
}

fn rust_raw_string_start(lexer: &Lexer<'_>) -> bool {
    let rest = lexer.rest();
    if let Some(after) = rest.strip_prefix('r') {
        let hashes = after.chars().take_while(|ch| *ch == '#').count();
        return after[hashes..].starts_with('"');
    }
    false
}

const PYTHON_KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while",
    "with", "yield",
];
const PYTHON_BUILTINS: &[&str] = &[
    "abs",
    "all",
    "any",
    "bool",
    "dict",
    "enumerate",
    "float",
    "int",
    "isinstance",
    "len",
    "list",
    "max",
    "min",
    "open",
    "print",
    "range",
    "repr",
    "set",
    "sorted",
    "str",
    "sum",
    "super",
    "tuple",
    "type",
    "zip",
];

fn python_spans(code: &str) -> Vec<Span> {
    let mut lexer = Lexer::new(code);
    let mut after_class = false;
    let mut after_def = false;
    while !lexer.eof() {
        let start = lexer.pos;
        if lexer.peek() == Some('#') {
            lexer.line_end();
            lexer.push(start, CodeRole::Comment);
        } else if lexer.starts_with("\"\"\"") || lexer.starts_with("'''") {
            let quote: String = lexer.rest().chars().take(3).collect();
            lexer.pos += 3;
            if let Some(offset) = lexer.rest().find(&quote) {
                lexer.pos += offset + 3;
            } else {
                lexer.pos = lexer.code.len();
            }
            lexer.push(start, CodeRole::String);
        } else if matches!(lexer.peek(), Some('"' | '\'')) {
            let quote = lexer.bump().unwrap_or('"');
            while let Some(ch) = lexer.bump() {
                if ch == '\\' {
                    lexer.bump();
                } else if ch == quote || ch == '\n' {
                    break;
                }
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek() == Some('@') {
            lexer.bump();
            eat_ident(&mut lexer);
            while lexer.peek() == Some('.') {
                lexer.bump();
                eat_ident(&mut lexer);
            }
            lexer.push(start, CodeRole::Decorator);
        } else if lexer.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lexer.take_while(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | 'x' | 'o' | 'b' | 'e')
            });
            lexer.push(start, CodeRole::Number);
        } else if lexer.peek().is_some_and(is_ident_start) {
            let Some(word) = eat_ident(&mut lexer) else {
                continue;
            };
            let role = if PYTHON_KEYWORDS.contains(&word) {
                after_class = word == "class";
                after_def = word == "def";
                CodeRole::Keyword
            } else if after_class {
                after_class = false;
                CodeRole::Type
            } else if after_def {
                after_def = false;
                CodeRole::Function
            } else if matches!(next_nonspace(&lexer), Some('(')) || PYTHON_BUILTINS.contains(&word)
            {
                CodeRole::Function
            } else if word.chars().next().is_some_and(char::is_uppercase) {
                CodeRole::Type
            } else {
                CodeRole::Text
            };
            if role != CodeRole::Text {
                lexer.push(start, role);
            }
        } else if lexer
            .peek()
            .is_some_and(|ch| "=+-*/%<>!&|^~?:".contains(ch))
        {
            lexer.bump();
            lexer.push(start, CodeRole::Operator);
        } else {
            lexer.bump();
        }
    }
    lexer.spans
}

const BASH_KEYWORDS: &[&str] = &[
    "case", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in", "select",
    "then", "until", "while",
];

fn bash_spans(code: &str) -> Vec<Span> {
    let mut lexer = Lexer::new(code);
    while !lexer.eof() {
        let start = lexer.pos;
        let preceded_by_space = start == 0
            || code[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        if lexer.peek() == Some('#') && preceded_by_space {
            lexer.line_end();
            lexer.push(start, CodeRole::Comment);
        } else if lexer.peek() == Some('\'') {
            lexer.bump();
            while let Some(ch) = lexer.bump() {
                if ch == '\'' {
                    break;
                }
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.peek() == Some('"') {
            lexer.bump();
            while let Some(ch) = lexer.bump() {
                if ch == '\\' {
                    lexer.bump();
                } else if ch == '"' {
                    break;
                }
            }
            lexer.push(start, CodeRole::String);
        } else if lexer.starts_with("${") {
            lexer.pos += 2;
            while let Some(ch) = lexer.bump() {
                if ch == '}' {
                    break;
                }
            }
            lexer.push(start, CodeRole::Variable);
        } else if lexer.peek() == Some('$') {
            lexer.bump();
            eat_ident(&mut lexer);
            lexer.push(start, CodeRole::Variable);
        } else if lexer.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lexer.take_while(|ch| ch.is_ascii_alphanumeric());
            lexer.push(start, CodeRole::Number);
        } else if lexer.peek().is_some_and(is_ident_start) {
            let Some(word) = eat_ident(&mut lexer) else {
                continue;
            };
            if BASH_KEYWORDS.contains(&word) {
                lexer.push(start, CodeRole::Keyword);
            }
        } else if lexer
            .peek()
            .is_some_and(|ch| "=+-*/%<>!&|^~?:".contains(ch))
        {
            lexer.bump();
            lexer.push(start, CodeRole::Operator);
        } else {
            lexer.bump();
        }
    }
    lexer.spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn language_aliases_canonicalize() {
        assert_eq!(language_id("rs").as_deref(), Some("rust"));
        assert_eq!(language_id("Python").as_deref(), Some("python"));
        assert_eq!(language_id("bash").as_deref(), Some("shellscript"));
        assert_eq!(language_id("javascript").as_deref(), Some("javascript"));
        assert_eq!(language_id(""), None);
        assert_eq!(display_language("rust,ignore"), "rust");
        assert_eq!(display_language(""), "text");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rust_lexer_marks_keywords_functions_strings_and_comments() {
        let code =
            "fn main() {\n    // note\n    let name = \"Ziel\";\n    println!(\"{name}\");\n}\n";
        let spans = rust_spans(code);
        let word = |needle: &str| -> Option<CodeRole> {
            let start = code.find(needle)?;
            spans
                .iter()
                .find(|span| span.range.start == start)
                .map(|span| span.role)
        };
        assert_eq!(word("fn"), Some(CodeRole::Keyword));
        assert_eq!(word("main"), Some(CodeRole::Function));
        assert_eq!(word("// note"), Some(CodeRole::Comment));
        assert_eq!(word("let"), Some(CodeRole::Keyword));
        assert_eq!(word("\"Ziel\""), Some(CodeRole::String));
        assert_eq!(word("println"), Some(CodeRole::Function));
        assert_eq!(word("42"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn python_lexer_marks_defs_classes_strings_and_decorators() {
        let code = "@decorator\ndef greet(name: str) -> None:\n    count = 3\n    print(\"hello\", name, count)\n";
        let spans = python_spans(code);
        let word = |needle: &str| -> Option<CodeRole> {
            let start = code.find(needle)?;
            spans
                .iter()
                .find(|span| span.range.start == start)
                .map(|span| span.role)
        };
        assert_eq!(word("@decorator"), Some(CodeRole::Decorator));
        assert_eq!(word("def"), Some(CodeRole::Keyword));
        assert_eq!(word("greet"), Some(CodeRole::Function));
        assert_eq!(word("\"hello\""), Some(CodeRole::String));
        assert_eq!(word("print"), Some(CodeRole::Function));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bash_lexer_marks_variables_comments_and_keywords() {
        let code = "#!/usr/bin/env bash\n# note\nfor name in \"$@\"; do\n  echo ${name}\ndone\n";
        let spans = bash_spans(code);
        let word = |needle: &str| -> Option<CodeRole> {
            let start = code.find(needle)?;
            spans
                .iter()
                .find(|span| span.range.start == start)
                .map(|span| span.role)
        };
        assert_eq!(word("#!"), Some(CodeRole::Comment));
        assert_eq!(word("# note"), Some(CodeRole::Comment));
        assert_eq!(word("for"), Some(CodeRole::Keyword));
        assert_eq!(word("\"$@\""), Some(CodeRole::String));
        assert_eq!(word("${name}"), Some(CodeRole::Variable));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn layout_job_uses_theme_colors_for_roles() {
        let theme = CodeTheme::preset(crate::theme::CodeThemeKind::Ink);
        let code = "fn main";
        let spans = vec![
            Span {
                range: 0..2,
                role: CodeRole::Keyword,
            },
            Span {
                range: 3..7,
                role: CodeRole::Function,
            },
        ];
        let job = layout_job(code, &spans, theme, FontId::monospace(12.), 400.);
        let colors: Vec<_> = job
            .sections
            .iter()
            .map(|section| {
                (
                    (section.byte_range.start.0, section.byte_range.end.0),
                    section.format.color,
                )
            })
            .collect();
        assert_eq!(
            colors,
            vec![
                ((0, 2), theme.keyword),
                ((2, 3), theme.text),
                ((3, 7), theme.function),
            ]
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rhai_lexer_marks_keywords_functions_strings_and_comments() {
        let code = r#"// adapter
fn request(ctx) {
    /* nested /* comment */ still inside */
    let url = "https://example.test";
    let marker = '字';
    json_encode(#{ q: ctx.query })
}
"#;
        let spans = lexical_spans(language_id("rhai").as_deref(), code);
        let word = |needle: &str| -> Option<CodeRole> {
            let start = code.find(needle)?;
            spans
                .iter()
                .find(|span| span.range.start == start)
                .map(|span| span.role)
        };
        assert_eq!(word("fn"), Some(CodeRole::Keyword));
        assert_eq!(word("request"), Some(CodeRole::Function));
        assert_eq!(word("let"), Some(CodeRole::Keyword));
        assert_eq!(word("json_encode"), Some(CodeRole::Function));
        assert_eq!(word("// adapter"), Some(CodeRole::Comment));
        assert_eq!(word("\"https://example.test\""), Some(CodeRole::String));
        assert_eq!(word("'字'"), Some(CodeRole::String));
        assert!(spans.iter().any(|span| span.role == CodeRole::Comment
            && &code[span.range.clone()] == "/* nested /* comment */ still inside */"));
        assert!(keywords(Some("rhai")).contains(&"throw"));
    }
}
