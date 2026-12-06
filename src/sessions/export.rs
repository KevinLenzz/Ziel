//! Bounded JSONL export of a branch's stored turns.
//!
//! This is the server-free automation surface shared by native and Web. It is
//! deliberately not a headless agent runner: executing a new prompt still
//! requires the app (and the configured provider). The output is one JSON
//! object per line so external scripts can consume it without a custom parser.

use serde_json::json;

use super::PAGE_SIZE;
use super::store::{SessionStore, ThreadId};

pub(crate) const MAX_EXPORT_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn jsonl(store: &mut dyn SessionStore, thread: ThreadId) -> Result<String, String> {
    let len = store.len(thread)?;
    let mut pairs = Vec::new();
    let mut before = len;
    while before > 0 {
        let page = store.page(thread, before, PAGE_SIZE.min(before))?;
        if page.is_empty() {
            break;
        }
        before -= page.len();
        pairs.extend(page);
    }
    pairs.reverse();
    let mut out = String::new();
    for (index, pair) in pairs.iter().enumerate() {
        let event = json!({
            "type": "turn",
            "index": index,
            "question": pair.question,
            "answer": pair.answer,
            "reasoning": pair.reasoning.as_ref().map(|reasoning| reasoning.text()),
            "failed": pair.failed(),
            "attachments": pair.attachments,
            "sources": pair.sources,
            "notices": pair.notices,
            "created_at": pair.created_at,
        });
        let line = format!("{event}\n");
        if !out.is_empty() && out.len() + line.len() > MAX_EXPORT_BYTES {
            out.push_str("{\"type\":\"truncated\"}\n");
            break;
        }
        out.push_str(&line);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session_store, sessions::store::StoredPair};

    fn pair(question: &str, answer: &str) -> StoredPair {
        StoredPair {
            question: question.into(),
            answer: answer.into(),
            reasoning: None,
            bookmarked: false,
            hidden: false,
            attachments: Vec::new(),
            created_at: None,
            sources: Vec::new(),
            notices: Vec::new(),
            alternatives: Vec::new(),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exports_every_page_in_order_as_jsonl() {
        let mut store = session_store::memory();
        for index in 0..PAGE_SIZE + 3 {
            store
                .append(7, &pair(&format!("q{index}"), &format!("a{index}")))
                .unwrap();
        }
        let text = jsonl(&mut *store, 7).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), PAGE_SIZE + 3);
        assert!(lines[0].contains("\"index\":0"));
        assert!(
            lines
                .last()
                .unwrap()
                .contains(&format!("\"index\":{}", PAGE_SIZE + 2))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn empty_thread_returns_an_empty_stream() {
        let mut store = session_store::memory();
        assert!(jsonl(&mut *store, 9).unwrap().is_empty());
    }
}
