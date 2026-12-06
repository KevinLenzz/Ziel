//! Stable TOML keys for the host's editable model-facing instructions. Applied
//! values are snapshot inputs to a run, never authority over its tools or UI.
//! Protocol framing (including the model identity and quoted-data boundaries)
//! is enforced separately from this catalog.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    agent_runtime as runtime,
    i18n::{self, Lang},
};

macro_rules! catalog {
    ($($name:ident => ($id:literal, $default:expr)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        pub(crate) enum Prompt {
            $(#[serde(rename = $id)] $name),+
        }

        impl Prompt {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            pub const fn id(self) -> &'static str {
                match self { $(Self::$name => $id),+ }
            }

            pub const fn default_text(self) -> &'static str {
                match self { $(Self::$name => $default),+ }
            }
        }
    };
}

catalog! {
    Conversation => ("conversation", ""),
    ConfigAssistant => ("config_assistant", "你是 Ziel 的配置助手。按用户意图只修改必要字段；为模型编排使用目录中的完整 provider 和 model，绝不猜测端点或型号。"),
    Review => ("review", runtime::DEFAULT_REVIEW_GUIDANCE),
    ContextReference => ("context_reference", ""),
    FileOnly => ("file_only", "请阅读随本条消息附加的文件。"),
    ImageReference => ("image_reference", runtime::DEFAULT_IMAGE_REFERENCE),
    DocumentReference => ("document_reference", runtime::DEFAULT_DOCUMENT_REFERENCE),
    WebSearch => ("web_search", runtime::DEFAULT_WEB_SEARCH_DESCRIPTION),
    WebEmptyQuery => ("web_empty_query", runtime::DEFAULT_WEB_SEARCH_EMPTY_QUERY),
    WebNoResults => ("web_no_results", runtime::DEFAULT_WEB_SEARCH_NO_RESULTS),
    WebFailure => ("web_failure", runtime::DEFAULT_WEB_SEARCH_FAILURE),
    WebEvidence => ("web_evidence", runtime::DEFAULT_WEB_SEARCH_EVIDENCE),
    WebRetry => ("web_retry", runtime::DEFAULT_TOOL_RETRY_HINT),
    Pane => ("pane", runtime::DEFAULT_PANE_DESCRIPTION),
    Desktop => ("desktop", runtime::DEFAULT_DESKTOP_DESCRIPTION),
    FindSkills => ("find_skills", runtime::DEFAULT_FIND_SKILLS_DESCRIPTION),
    ReadSkill => ("read_skill", runtime::DEFAULT_READ_SKILL_DESCRIPTION),
    PaneSkill => ("pane_skill", include_str!("../../assets/skills/pane-control.md")),
    DocumentSkill => ("document_skill", include_str!("../../assets/skills/document-parsing.md")),
    VisionSkill => ("vision_skill", include_str!("../../assets/skills/vision-fallback.md")),
    WasmParserSkill => ("wasm_parser_skill", include_str!("../../assets/skills/wasm-js-parser.md")),
    RepoNodeZh => ("repo_node_zh", crate::sessions::repo_node_prompt(Lang::Zh)),
    RepoNodeEn => ("repo_node_en", crate::sessions::repo_node_prompt(Lang::En)),
}

impl Prompt {
    pub fn title(self, lang: Lang) -> &'static str {
        i18n::prompt_title(lang, self)
    }

    /// Previously shipped defaults. A stored value equal to one of these was
    /// never a user edit, so it migrates to the current default instead of
    /// pinning stale instructions forever.
    const fn legacy_defaults(self) -> &'static [&'static str] {
        match self {
            Self::Pane => &[LEGACY_PANE_DESCRIPTION],
            _ => &[],
        }
    }
}

const LEGACY_PANE_DESCRIPTION: &str = "List, read, open, close, move, focus or change panes in the Ziel harness. Use it when the user refers to a pane by position (left/right/top/bottom), asks what a pane contains, or asks to open, close or rearrange panes. pane/target are tab ids returned by action=list; omit pane to use the focused tab. The main conversation view is permanent: a second conversation cannot be opened, and the conversation tab cannot be closed, replaced or moved. Call read_skill with name pane-control for the full layout contract, view names, placement rules and native/wasm differences.";

/// Only overrides live in Book; the canonical editable TOML includes defaults
/// too so users and the configuration assistant can discover all the keys.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Prompts(BTreeMap<Prompt, String>);

impl Prompts {
    pub fn get(&self, prompt: Prompt) -> &str {
        self.0
            .get(&prompt)
            .map_or_else(|| prompt.default_text(), String::as_str)
    }

    pub fn set(&mut self, prompt: Prompt, text: &str) {
        if text == prompt.default_text() {
            self.0.remove(&prompt);
        } else {
            self.0.insert(prompt, text.to_owned());
        }
    }

    pub fn into_overrides(mut self) -> Self {
        self.0.retain(|prompt, text| {
            text != prompt.default_text() && !prompt.legacy_defaults().contains(&text.as_str())
        });
        self
    }

    pub fn complete(&self) -> Self {
        Self(
            Prompt::ALL
                .iter()
                .map(|&p| (p, self.get(p).to_owned()))
                .collect(),
        )
    }

    pub fn validate(&self) -> Result<(), String> {
        for (&prompt, value) in &self.0 {
            if value.len() > 16 * 1024 || value.contains('\0') {
                return Err(format!(
                    "[prompts].{}: expected at most 16 KiB of text without NUL",
                    prompt.id()
                ));
            }
            if matches!(
                prompt,
                Prompt::ConfigAssistant
                    | Prompt::Review
                    | Prompt::FileOnly
                    | Prompt::RepoNodeZh
                    | Prompt::RepoNodeEn
            ) && value.trim().is_empty()
            {
                return Err(format!(
                    "[prompts].{}: expected non-empty instructions",
                    prompt.id()
                ));
            }
        }
        Ok(())
    }

    pub fn runtime(&self) -> runtime::RunPrompts {
        let get = |prompt| self.get(prompt).to_owned();
        runtime::RunPrompts {
            tool_retry_hint: get(Prompt::WebRetry),
            web_search_description: get(Prompt::WebSearch),
            web_search_empty_query: get(Prompt::WebEmptyQuery),
            web_search_no_results: get(Prompt::WebNoResults),
            web_search_failure: get(Prompt::WebFailure),
            web_search_evidence: get(Prompt::WebEvidence),
            pane_description: get(Prompt::Pane),
            desktop_description: get(Prompt::Desktop),
            find_skills_description: get(Prompt::FindSkills),
            read_skill_description: get(Prompt::ReadSkill),
            local_skills: Vec::new(),
            image_reference: get(Prompt::ImageReference),
            document_reference: get(Prompt::DocumentReference),
            skills: self.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn legacy_defaults_migrate_to_the_current_default_but_user_edits_survive() {
        let mut prompts = Prompts::default();
        prompts.set(Prompt::Pane, LEGACY_PANE_DESCRIPTION);
        prompts.set(Prompt::Conversation, "keep answers short");
        let normalized = prompts.into_overrides();
        assert_eq!(
            normalized.get(Prompt::Pane),
            Prompt::Pane.default_text(),
            "an old shipped default must not become a permanent override"
        );
        assert_eq!(normalized.get(Prompt::Conversation), "keep answers short");
        assert_ne!(Prompt::Pane.default_text(), LEGACY_PANE_DESCRIPTION);
    }
}
