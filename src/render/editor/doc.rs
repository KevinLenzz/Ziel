use std::collections::HashSet;
use std::path::Path;

use super::*;
use crate::{
    code_block,
    i18n::{self, Key as I18nKey},
};

impl EditorDoc {
    pub(crate) fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    pub(crate) fn saved_text(&self) -> &str {
        &self.saved
    }

    /// A programmatic draft replacement invalidates completion byte ranges.
    pub(crate) fn replace_text(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        self.completion = Completion::default();
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved.clone_from(&self.text);
    }

    pub(super) fn replace_prefix(&mut self, completion: &Completion, candidate: &str) -> usize {
        self.text.replace_range(completion.range.clone(), candidate);
        self.text[..completion.range.start].chars().count() + candidate.chars().count()
    }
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

impl EditorDoc {
    /// Dismisses the popup when the caret moved without a text edit. Clicking a
    /// token (or an arrow-key caret move) must not show completions for it;
    /// only typing refreshes the list.
    pub(crate) fn dismiss_completion_on_cursor_move(&mut self, cursor_index: usize) {
        if self.completion.open && self.completion.cursor != cursor_index {
            self.completion.open = false;
            self.completion.suppressed = None;
        }
    }

    /// Refreshes the completion popup from the cursor position. `prefix` is the
    /// identifier ending at the cursor; a new identifier clears a previous Esc
    /// dismissal, and shorter-than-two prefixes never open the popup.
    pub(crate) fn refresh_completion(
        &mut self,
        cursor_index: usize,
        edited: bool,
        language: Option<&str>,
    ) {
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

/// Keywords/builtins plus identifiers already used in the document, filtered by
/// the typed prefix. Bounded and allocation-light enough for every keystroke.
pub(crate) fn completion_candidates(
    language: Option<&str>,
    text: &str,
    prefix: &str,
) -> Vec<String> {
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
