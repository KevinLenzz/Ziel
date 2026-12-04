//! Built-in, read-only skills for attachment fallback.
//!
//! The model discovers these through two host-registered tools. Skills are
//! Markdown embedded in the binary, so both the native and wasm builds can
//! list and read them without a filesystem. A skill may describe a wasm-only
//! `eval_js` workflow, but executing it still requires a user-configured Rhai
//! adapter: the model never gets a generic code-execution tool.

use ziel_agent_core::{Tool, ToolError, ToolErrorKind, ToolOutput};

use crate::{
    agent_runtime::decode_tool_args,
    prompts::{Prompt, Prompts},
};

pub(crate) struct Skill {
    pub name: &'static str,
    pub summary: &'static str,
    body: Prompt,
}

pub(crate) const SKILLS: &[Skill] = &[
    Skill {
        name: "pane-control",
        summary: "Listing/reading/opening/closing/moving Ziel harness panes through harness_pane",
        body: Prompt::PaneSkill,
    },
    Skill {
        name: "document-parsing",
        summary: "How Ziel extracts PDF/DOCX/PPTX/DOC/PPT text and when custom parsers run",
        body: Prompt::DocumentSkill,
    },
    Skill {
        name: "vision-fallback",
        summary: "How image attachments are sent to the model or transcribed by a provider",
        body: Prompt::VisionSkill,
    },
    Skill {
        name: "wasm-js-parser",
        summary: "Writing a document adapter that calls an online JS parser on wasm",
        body: Prompt::WasmParserSkill,
    },
];

fn find(query: &str, prompts: &Prompts) -> Vec<&'static Skill> {
    let query = query.to_ascii_lowercase();
    let mut matches: Vec<_> = SKILLS
        .iter()
        .filter(|skill| {
            query.is_empty()
                || skill.name.to_ascii_lowercase().contains(&query)
                || skill.summary.to_ascii_lowercase().contains(&query)
                || prompts
                    .get(skill.body)
                    .to_ascii_lowercase()
                    .contains(&query)
        })
        .collect();
    if matches.is_empty() {
        matches = SKILLS.iter().collect();
    }
    matches
}

pub(crate) fn get(name: &str) -> Option<&'static Skill> {
    let name = name.trim().to_ascii_lowercase();
    SKILLS
        .iter()
        .find(|skill| skill.name.eq_ignore_ascii_case(&name))
        .or_else(|| {
            SKILLS
                .iter()
                .find(|skill| skill.name.to_ascii_lowercase().contains(&name))
        })
}

#[derive(serde::Deserialize)]
struct FindArgs {
    #[serde(default)]
    query: String,
}

#[derive(serde::Deserialize)]
struct ReadArgs {
    name: String,
}

pub(super) fn tools(
    find_description: String,
    read_description: String,
    prompts: Prompts,
) -> [Tool; 2] {
    let index = std::sync::Arc::new(prompts);
    let bodies = std::sync::Arc::clone(&index);
    [
        Tool::new(
            "find_skills",
            find_description,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "What to look for, for example `pdf`, `docx` or `image`."
                    }
                }
            }),
            move |args| {
                let index = std::sync::Arc::clone(&index);
                Box::pin(async move {
                    let args: FindArgs = decode_tool_args(args)?;
                    let matches = find(args.query.trim(), &index);
                    let mut out = String::from("Ziel 内置 skills：\n");
                    for skill in matches {
                        out.push_str(&format!("- {}：{}\n", skill.name, skill.summary));
                    }
                    out.push_str("使用 read_skill(name) 读取完整说明。");
                    Ok(ToolOutput::Text(out))
                })
            },
        ),
        Tool::new(
            "read_skill",
            read_description,
            serde_json::json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Skill name from find_skills." }
                },
                "required": ["name"]
            }),
            move |args| {
                let bodies = std::sync::Arc::clone(&bodies);
                Box::pin(async move {
                    let args: ReadArgs = decode_tool_args(args)?;
                    get(&args.name)
                        .map(|skill| ToolOutput::Text(bodies.get(skill.body).to_owned()))
                        .ok_or_else(|| ToolError::new(ToolErrorKind::Other, "the tool failed"))
                })
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn find_and_read_are_case_insensitive_and_never_empty() {
        let mut prompts = Prompts::default();
        assert_eq!(find("PDF", &prompts)[0].name, "document-parsing");
        assert_eq!(get("WASM-JS-PARSER").unwrap().name, "wasm-js-parser");
        let pane = get("pane-control").expect("pane-control skill is built in");
        assert!(prompts.get(pane.body).contains("harness_pane"));
        assert!(prompts.get(pane.body).contains("action=open"));
        assert!(prompts.get(pane.body).contains("Protected main pane"));
        assert!(!find("definitely missing", &prompts).is_empty());
        prompts.set(pane.body, "my custom workflow marker");
        assert_eq!(find("workflow marker", &prompts)[0].name, "pane-control");
        assert!(get("definitely missing").is_none());
    }
}
