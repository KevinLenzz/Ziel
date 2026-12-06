//! Hierarchical, editable TOML mirror of every Ziel configuration item.
//!
//! The TOML document is the human/AI-editable view of the settings that also
//! live in [`Book`]: UI and themes, default model configuration, provider
//! entries, keybindings, node templates, workspace/node settings and each
//! session's AI configuration. Transcripts, bookmarks, archive flags and other
//! conversation state deliberately stay in the normal session storage.
//!
//! Structural lists are updated by stable identity, never re-created: nodes are
//! matched by id, sessions by their root thread id, and a document that omits a
//! workspace or node leaves it untouched. This keeps direct file edits from
//! destroying conversations.

use std::{collections::HashSet, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    ai_config::AiConfig,
    documents::DocProvider,
    editor::SoftWrap,
    file_tree::FileTreeDefault,
    i18n::Lang,
    keymap::KeyBindingRecord,
    prompts::Prompts,
    sessions::{
        Book, ModelProviderSettings, Node, NodeTemplate, REPO_NODE_TEMPLATE_NAME,
        normalize_node_folder, validate_node_folder,
    },
    theme::{CodeTheme, ThemeKind},
    vision::ImageProvider,
    voice::VoiceProvider,
    websearch::WebProvider,
};

pub(crate) const VERSION: u32 = 1;

/// Written at the top of every generated document. `toml` parsing ignores it;
/// user-edited files may drop it, so it is not part of validation.
pub(crate) const HEADER: &str = "\
# Ziel configuration. Edit directly or through the in-app assistant.
# Every entry below is a configuration item; transcripts and conversation
# state remain in the session store. The desktop app hot-reloads this file.
";

#[derive(Serialize, Deserialize)]
pub(crate) struct Document {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub ui: Ui,
    #[serde(default)]
    pub code_theme: CodeTheme,
    #[serde(default)]
    pub defaults: AiConfig,
    #[serde(default)]
    pub models: Models,
    #[serde(default)]
    pub prompts: Prompts,
    #[serde(default)]
    pub web: Web,
    #[serde(default)]
    pub voice: Voice,
    #[serde(default)]
    pub images: Images,
    #[serde(default)]
    pub documents: Documents,
    #[serde(default)]
    pub desktop: crate::desktop::DesktopConfig,
    #[serde(default)]
    pub mcp: Mcp,
    #[serde(default)]
    pub keybindings: Vec<KeyBindingRecord>,
    #[serde(default)]
    pub local_skills: Vec<crate::sessions::LocalSkill>,
    #[serde(default)]
    pub node_templates: Vec<NodeTemplate>,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceEntry>,
}

fn default_version() -> u32 {
    VERSION
}

fn default_language() -> Lang {
    Lang::detect()
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Ui {
    #[serde(default = "default_language")]
    pub language: Lang,
    #[serde(default)]
    pub theme: ThemeKind,
    #[serde(default = "default_light_theme")]
    pub light_theme: ThemeKind,
    #[serde(default = "default_dark_theme")]
    pub dark_theme: ThemeKind,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default)]
    pub file_tree_default: FileTreeDefault,
    #[serde(default)]
    pub editor_wrap: SoftWrap,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            language: default_language(),
            theme: ThemeKind::default(),
            light_theme: default_light_theme(),
            dark_theme: default_dark_theme(),
            font_size: default_font_size(),
            file_tree_default: FileTreeDefault::default(),
            editor_wrap: SoftWrap::default(),
        }
    }
}

fn default_light_theme() -> ThemeKind {
    ThemeKind::DefaultLight
}

fn default_dark_theme() -> ThemeKind {
    ThemeKind::DefaultDark
}

fn default_font_size() -> f32 {
    crate::theme::DEFAULT_UI_FONT_SIZE
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Models {
    #[serde(default)]
    pub providers: Vec<ModelProviderSettings>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Web {
    #[serde(default)]
    pub providers: Vec<WebProvider>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Voice {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub providers: Vec<VoiceProvider>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Images {
    #[serde(default)]
    pub active: Option<u64>,
    #[serde(default)]
    pub providers: Vec<ImageProvider>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Documents {
    #[serde(default)]
    pub active: Option<u64>,
    #[serde(default)]
    pub providers: Vec<DocProvider>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Mcp {
    #[serde(default)]
    pub servers: Vec<crate::mcp::McpServer>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct WorkspaceEntry {
    pub title: String,
    #[serde(default)]
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub auto_memory: bool,
    #[serde(default)]
    pub default_config: Option<AiConfig>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// One entry per session, keyed by the root thread id so switching to a
    /// conversation branch does not move the setting in the file.
    #[serde(default)]
    pub sessions: Vec<SessionEntry>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SessionEntry {
    pub thread: u64,
    pub config: AiConfig,
}

impl Document {
    pub fn from_book(book: &Book) -> Self {
        Self {
            version: VERSION,
            ui: Ui {
                language: book.language,
                theme: book.theme,
                light_theme: book.light_theme,
                dark_theme: book.dark_theme,
                font_size: book.font_size,
                file_tree_default: book.file_tree_default,
                editor_wrap: book.editor_wrap,
            },
            code_theme: book.code_theme,
            defaults: book.default_config.clone(),
            models: Models {
                providers: book
                    .model_providers
                    .iter()
                    .cloned()
                    .map(|mut provider| {
                        provider.api_key = crate::secrets::reference_for(
                            "model",
                            &crate::secrets::stable_id(&provider.base),
                            &provider.base,
                            &provider.api_key,
                        );
                        provider
                    })
                    .collect(),
            },
            prompts: book.prompts.complete(),
            web: Web {
                providers: book
                    .web_providers
                    .iter()
                    .cloned()
                    .map(|mut provider| {
                        provider.api_key = crate::secrets::reference_for(
                            "web",
                            &provider.id.to_string(),
                            &provider.endpoint,
                            &provider.api_key,
                        );
                        provider
                    })
                    .collect(),
            },
            voice: Voice {
                language: book.voice_language.clone(),
                providers: book
                    .voice_providers
                    .iter()
                    .cloned()
                    .map(|mut provider| {
                        provider.api_key = crate::secrets::reference_for(
                            "voice",
                            &provider.id.to_string(),
                            &provider.endpoint,
                            &provider.api_key,
                        );
                        provider
                    })
                    .collect(),
            },
            images: Images {
                active: book.active_image_provider,
                providers: book
                    .image_providers
                    .iter()
                    .cloned()
                    .map(|mut provider| {
                        provider.api_key = crate::secrets::reference_for(
                            "image",
                            &provider.id.to_string(),
                            &provider.endpoint,
                            &provider.api_key,
                        );
                        provider
                    })
                    .collect(),
            },
            documents: Documents {
                active: book.active_doc_provider,
                providers: book
                    .doc_providers
                    .iter()
                    .cloned()
                    .map(|mut provider| {
                        provider.api_key = crate::secrets::reference_for(
                            "document",
                            &provider.id.to_string(),
                            &provider.endpoint,
                            &provider.api_key,
                        );
                        provider
                    })
                    .collect(),
            },
            desktop: book.desktop.clone(),
            mcp: Mcp {
                servers: book
                    .mcp_servers
                    .iter()
                    .cloned()
                    .map(|mut server| {
                        server.bearer = crate::secrets::reference_for(
                            "mcp",
                            &server.id.to_string(),
                            &server.url,
                            &server.bearer,
                        );
                        server
                    })
                    .collect(),
            },
            keybindings: book.keybindings.clone(),
            local_skills: book.local_skills.clone(),
            node_templates: book.node_templates.clone(),
            workspaces: book
                .workspaces
                .iter()
                .enumerate()
                .map(|(workspace, entry)| WorkspaceEntry {
                    title: entry.title.clone(),
                    root: entry.root.clone(),
                    auto_memory: entry.auto_memory,
                    default_config: entry.default_config.clone(),
                    nodes: entry.nodes.clone(),
                    sessions: book
                        .sessions
                        .iter()
                        .filter(|session| session.workspace == workspace)
                        .filter_map(|session| {
                            Some(SessionEntry {
                                thread: session.threads.first()?.id,
                                config: session.config.clone(),
                            })
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    pub fn to_toml(&self) -> Result<String, String> {
        let body =
            toml::to_string_pretty(self).map_err(|error| format!("无法生成 TOML 配置：{error}"))?;
        Ok(format!("{HEADER}\n{body}"))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error| format!("TOML 解析失败：{error}"))
    }

    /// Checks every value that could make the settings unusable. The caller
    /// applies only after this succeeds, so a rejected file/hot reload never
    /// leaves a half-applied configuration.
    pub fn validate(&self, book: &Book) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!(
                "配置文件版本为 {}，当前只支持版本 {VERSION}",
                self.version
            ));
        }
        self.prompts.validate()?;
        crate::desktop::validate(&self.desktop)?;
        self.validate_review_routes(book)?;
        validate_providers("联网", &self.web.providers, |provider| {
            (
                provider.id,
                provider.name.as_str(),
                provider.script.as_str(),
            )
        })?;
        validate_providers("语音", &self.voice.providers, |provider| {
            (
                provider.id,
                provider.name.as_str(),
                provider.script.as_str(),
            )
        })?;
        validate_providers("图片", &self.images.providers, |provider| {
            (
                provider.id,
                provider.name.as_str(),
                provider.script.as_str(),
            )
        })?;
        validate_providers("文档", &self.documents.providers, |provider| {
            (
                provider.id,
                provider.name.as_str(),
                provider.script.as_str(),
            )
        })?;
        if let Some(active) = self.images.active
            && !self
                .images
                .providers
                .iter()
                .any(|provider| provider.id == active)
        {
            return Err(format!("图片识别 active 指向不存在的提供方 {active}"));
        }
        if let Some(active) = self.documents.active
            && !self
                .documents
                .providers
                .iter()
                .any(|provider| provider.id == active)
        {
            return Err(format!("文档解析 active 指向不存在的提供方 {active}"));
        }
        let mut mcp_ids = HashSet::new();
        let mut mcp_names = HashSet::new();
        for server in &self.mcp.servers {
            if !mcp_ids.insert(server.id) {
                return Err(format!("MCP 服务器 id 重复：{}", server.id));
            }
            if !mcp_names.insert(server.name.trim().to_lowercase()) {
                return Err(format!("MCP 服务器名称重复：{}", server.name));
            }
            server.validate()?;
        }
        let mut skill_names = HashSet::new();
        for skill in &self.local_skills {
            let name = skill.name.trim();
            if name.is_empty() || skill.body.trim().is_empty() {
                return Err("本地 skill 的名称和正文均为必填".into());
            }
            if name.len() > 128 || skill.summary.len() > 512 || skill.body.len() > 64 * 1024 {
                return Err(format!("本地 skill「{name}」超过大小限制"));
            }
            if crate::skills::is_builtin_name(name) {
                return Err(format!("本地 skill 不能与内置 skill 同名：{name}"));
            }
            if !skill_names.insert(name.to_lowercase()) {
                return Err(format!("本地 skill 名称重复：{name}"));
            }
        }
        let mut seen_templates = HashSet::new();
        for template in &self.node_templates {
            let name = template.name.trim();
            if name.is_empty() || template.prompt.trim().is_empty() {
                return Err("节点模板的名称和提示词均为必填".into());
            }
            if name.eq_ignore_ascii_case(REPO_NODE_TEMPLATE_NAME) {
                return Err(format!("节点模板名「{name}」与内置 Repo Node 冲突"));
            }
            if !seen_templates.insert(name.to_lowercase()) {
                return Err(format!("节点模板名重复：{name}"));
            }
        }
        if self.workspaces.len() > book.workspaces.len() {
            return Err(
                "配置文件中的工作区数量多于当前工作区；不支持通过配置文件新建工作区".into(),
            );
        }
        for (workspace, entry) in self.workspaces.iter().enumerate() {
            if entry.title.trim().is_empty() {
                return Err(format!("第 {} 个工作区的名称不能为空", workspace + 1));
            }
            let existing = &book.workspaces[workspace];
            let mut ids = HashSet::new();
            let mut titles = existing
                .nodes
                .iter()
                .enumerate()
                .map(|(index, node)| (node.id, index, node.title.to_lowercase()))
                .collect::<Vec<_>>();
            for node in &entry.nodes {
                if !ids.insert(node.id) {
                    return Err(format!("节点 id 重复：{}", node.id));
                }
                let Some(position) = existing.nodes.iter().position(|row| row.id == node.id) else {
                    return Err(format!(
                        "节点 id {} 不属于工作区「{}」；不支持通过配置文件新建节点",
                        node.id, existing.title
                    ));
                };
                if node.title.trim().is_empty()
                    || node.prompt.trim().is_empty()
                    || node.folder.trim().is_empty()
                {
                    return Err(format!("节点 {} 的名称、子文件夹和提示词均为必填", node.id));
                }
                validate_node_folder(&node.folder)
                    .map_err(|error| format!("节点「{}」子文件夹无效：{error}", node.title))?;
                if let Some(row) = titles.iter_mut().find(|(id, _, _)| *id == node.id) {
                    row.1 = position;
                    row.2 = node.title.trim().to_lowercase();
                }
            }
            let mut seen = HashSet::new();
            for (_, _, title) in &titles {
                if !seen.insert(title.clone()) {
                    return Err(format!("工作区「{}」存在重复节点名：{title}", entry.title));
                }
            }
            let mut threads = HashSet::new();
            for session in &entry.sessions {
                if !threads.insert(session.thread) {
                    return Err(format!("会话配置重复：thread {}", session.thread));
                }
                let found = book.sessions.iter().any(|row| {
                    row.workspace == workspace
                        && row
                            .threads
                            .first()
                            .is_some_and(|thread| thread.id == session.thread)
                });
                if !found {
                    return Err(format!(
                        "工作区「{}」中不存在根 thread {} 的会话",
                        entry.title, session.thread
                    ));
                }
            }
        }
        Ok(())
    }

    /// Model IDs are never inferred from free-form text. Validate newly chosen
    /// reviewers against the same endpoint's discovered catalog. An existing
    /// selection may be offline after discovery; an ordinary send will refuse
    /// to run it until it returns or the user explicitly changes the route.
    fn validate_review_routes(&self, book: &Book) -> Result<(), String> {
        let check = |config: &AiConfig, previous: Option<&AiConfig>| {
            let Some(key) = &config.review_model else {
                return Ok(());
            };
            if config.is_local_demo()
                || key.model.trim().is_empty()
                || key.provider == crate::provider::DEMO_PROVIDER_ID
            {
                return Err("review_model requires two real model selections".to_owned());
            }
            if previous.and_then(|config| config.review_model.as_ref()) == Some(key) {
                return Ok(());
            }
            let configured =
                self.models.providers.iter().any(|provider| {
                    provider.endpoint_id().as_deref() == Some(key.provider.as_str())
                });
            if !configured
                || !book
                    .cached_models(&key.provider)
                    .iter()
                    .any(|model| &model.key == key)
            {
                return Err(format!(
                    "review_model is not in the discovered catalog: {} / {}",
                    key.provider, key.model
                ));
            }
            Ok(())
        };
        check(&self.defaults, Some(&book.default_config))?;
        for (index, workspace) in self.workspaces.iter().enumerate() {
            if let Some(config) = &workspace.default_config {
                check(
                    config,
                    book.workspaces
                        .get(index)
                        .and_then(|w| w.default_config.as_ref()),
                )?;
            }
            for entry in &workspace.sessions {
                let previous = book
                    .sessions
                    .iter()
                    .find(|s| s.threads.first().is_some_and(|t| t.id == entry.thread));
                check(&entry.config, previous.map(|s| &s.config))?;
            }
        }
        Ok(())
    }

    /// Applies a validated document. Missing workspaces/nodes/sessions keep
    /// their current values; listed entries update in place.
    pub fn apply(self, book: &mut Book) -> Result<(), String> {
        self.validate(book)?;
        let Document {
            version: _,
            ui,
            code_theme,
            defaults,
            models,
            prompts,
            web,
            voice,
            images,
            documents,
            desktop,
            mcp,
            keybindings,
            local_skills,
            node_templates,
            workspaces,
        } = self;
        book.language = ui.language;
        book.theme = ui.theme;
        book.light_theme = ui.light_theme;
        book.dark_theme = ui.dark_theme;
        book.font_size = ui.font_size.clamp(
            crate::theme::MIN_UI_FONT_SIZE,
            crate::theme::MAX_UI_FONT_SIZE,
        );
        book.file_tree_default = ui.file_tree_default;
        book.editor_wrap = ui.editor_wrap;
        book.code_theme = code_theme;
        book.default_config = defaults;
        book.model_providers = models
            .providers
            .into_iter()
            .map(|mut provider| {
                provider.api_key =
                    crate::secrets::resolve_or_inline(&provider.api_key, &provider.base)
                        .unwrap_or_default();
                provider
            })
            .collect();
        book.prompts = prompts.into_overrides();
        book.web_providers = web
            .providers
            .into_iter()
            .map(|mut provider| {
                provider.api_key =
                    crate::secrets::resolve_or_inline(&provider.api_key, &provider.endpoint)
                        .unwrap_or_default();
                provider
            })
            .collect();
        book.voice_providers = voice
            .providers
            .into_iter()
            .map(|mut provider| {
                provider.api_key =
                    crate::secrets::resolve_or_inline(&provider.api_key, &provider.endpoint)
                        .unwrap_or_default();
                provider
            })
            .collect();
        book.voice_language = voice.language;
        book.image_providers = images
            .providers
            .into_iter()
            .map(|mut provider| {
                provider.api_key =
                    crate::secrets::resolve_or_inline(&provider.api_key, &provider.endpoint)
                        .unwrap_or_default();
                provider
            })
            .collect();
        book.active_image_provider = images.active;
        book.doc_providers = documents
            .providers
            .into_iter()
            .map(|mut provider| {
                provider.api_key =
                    crate::secrets::resolve_or_inline(&provider.api_key, &provider.endpoint)
                        .unwrap_or_default();
                provider
            })
            .collect();
        book.active_doc_provider = documents.active;
        book.desktop = desktop;
        book.mcp_servers = mcp
            .servers
            .into_iter()
            .map(|mut server| {
                server.bearer = crate::secrets::resolve_or_inline(&server.bearer, &server.url)
                    .unwrap_or_default();
                server
            })
            .collect();
        book.keybindings = keybindings;
        book.local_skills = local_skills;
        book.node_templates = node_templates;
        for (workspace, entry) in workspaces.into_iter().enumerate() {
            book.workspaces[workspace].title = entry.title.trim().to_owned();
            book.workspaces[workspace].root = entry.root;
            book.workspaces[workspace].auto_memory = entry.auto_memory;
            book.workspaces[workspace].default_config = entry.default_config;
            for node in entry.nodes {
                if let Some(existing) = book.workspaces[workspace]
                    .nodes
                    .iter_mut()
                    .find(|row| row.id == node.id)
                {
                    existing.title = node.title.trim().to_owned();
                    existing.folder = normalize_node_folder(&node.folder)
                        .map_err(|error| format!("节点「{}」子文件夹无效：{error}", node.title))?;
                    existing.prompt = node.prompt.trim().to_owned();
                    existing.repo = node.repo;
                }
            }
            for entry in entry.sessions {
                if let Some(session) = book.sessions.iter_mut().find(|session| {
                    session.workspace == workspace
                        && session
                            .threads
                            .first()
                            .is_some_and(|thread| thread.id == entry.thread)
                }) {
                    session.config = entry.config;
                }
            }
        }
        // A subagent may narrow its permission through the file, never promote
        // itself above the parent that delegated it.
        let caps = book
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(index, session)| {
                let parent = session.parent?;
                let parent = book
                    .sessions
                    .iter()
                    .position(|row| row.threads.iter().any(|thread| thread.id == parent))?;
                Some((index, book.sessions[parent].config.permission))
            })
            .collect::<Vec<_>>();
        for (index, parent) in caps {
            let child = &mut book.sessions[index].config.permission;
            *child = parent.delegated(*child);
        }
        book.default_config.migrate_demo_model();
        for workspace in &mut book.workspaces {
            if let Some(config) = workspace.default_config.as_mut() {
                config.migrate_demo_model();
            }
        }
        for session in &mut book.sessions {
            session.config.migrate_demo_model();
        }
        Ok(())
    }
}

fn validate_providers<T>(
    label: &str,
    providers: &[T],
    row: impl Fn(&T) -> (u64, &str, &str),
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for provider in providers {
        let (id, name, script) = row(provider);
        if !seen.insert(id) {
            return Err(format!("{label}提供方 id 重复：{id}"));
        }
        crate::adapter::check_script(script, &["request", "parse"])
            .map_err(|error| format!("{label}提供方「{name}」适配脚本无效：{error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        provider::test_catalog,
        session_store,
        sessions::{Book, NodeTemplate, REPO_NODE_TEMPLATE_NAME},
    };

    fn configured_book() -> (Book, usize, u64) {
        let mut book = Book::demo(&["one"]);
        let mut store = session_store::memory();
        book.model_providers.push(ModelProviderSettings {
            base: "https://example.test/v1".into(),
            api_key: "test-key".into(),
        });
        let node = book
            .add_node(1, "Core", "crates/core", "节点提示词", true)
            .unwrap();
        let id = book.reserve(&mut *store).unwrap();
        let session = book.create(1, Some(node), "node session".into(), id, None);
        book.node_templates.push(NodeTemplate {
            name: "Review".into(),
            prompt: "audit".into(),
        });
        book.doc_providers.push(DocProvider::new(1));
        book.desktop = crate::desktop::DesktopConfig {
            enabled: true,
            executable: "/usr/bin/agent-desktop".into(),
        };
        book.language = Lang::En;
        book.font_size = 18.;
        book.sessions[session]
            .config
            .select_model(&test_catalog()[1]);
        book.sessions[session].config.thinking_on = true;
        (book, session, node)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn document_round_trips_every_configuration_section() {
        let (mut book, session, node) = configured_book();
        book.mcp_servers.push(crate::mcp::McpServer {
            id: 7,
            name: "docs".into(),
            enabled: true,
            url: "https://example.test/mcp".into(),
            ..Default::default()
        });
        book.local_skills.push(crate::sessions::LocalSkill {
            name: "team-style".into(),
            summary: "repo conventions".into(),
            body: "Prefer small patches.".into(),
        });
        book.sessions[session].config.plan_mode = true;
        book.sessions[session].config.sandbox =
            crate::capabilities::policy::SandboxMode::WorkspaceWrite;
        book.sessions[session].config.approval =
            crate::capabilities::policy::ApprovalPolicy::OnRequest;
        book.sessions[session].config.exec_rules = vec![crate::capabilities::policy::ExecRule {
            prefix: "cargo test".into(),
            action: crate::capabilities::policy::RuleAction::Allow,
        }];
        let mcp_servers = book.mcp_servers.clone();
        let local_skills = book.local_skills.clone();
        let document = Document::from_book(&book);
        let toml = document.to_toml().unwrap();
        assert!(!toml.contains("test-key"));
        assert!(toml.contains("keyring:") || toml.contains("memory:"));
        for section in [
            "[ui]",
            "[defaults]",
            "[prompts]",
            "[[models.providers]]",
            "[[web.providers]]",
            "[[voice.providers]]",
            "[[images.providers]]",
            "[[documents.providers]]",
            "[desktop]",
            "[[mcp.servers]]",
            "[[local_skills]]",
            "[[node_templates]]",
            "[[workspaces]]",
            "[[workspaces.nodes]]",
            "[[workspaces.sessions]]",
        ] {
            assert!(toml.contains(section), "missing {section}:\n{toml}");
        }
        let parsed = Document::parse(&toml).unwrap();
        let templates = book.node_templates.clone();
        let model_providers = book.model_providers.clone();
        let mut restored = book;
        restored.language = Lang::Zh;
        restored.font_size = crate::theme::DEFAULT_UI_FONT_SIZE;
        restored.node_templates.clear();
        restored.sessions[session].config = AiConfig::default();
        parsed.apply(&mut restored).unwrap();
        assert_eq!(restored.language, Lang::En);
        assert_eq!(restored.font_size, 18.);
        assert_eq!(restored.node_templates, templates);
        assert_eq!(restored.model_providers.len(), model_providers.len());
        assert_eq!(restored.mcp_servers, mcp_servers);
        assert_eq!(restored.local_skills, local_skills);
        assert_eq!(restored.model_providers[0].api_key, "test-key");
        assert_eq!(
            restored.desktop,
            crate::desktop::DesktopConfig {
                enabled: true,
                executable: "/usr/bin/agent-desktop".into(),
            }
        );
        assert_eq!(
            restored
                .node(1, Some(node))
                .map(|node| node.prompt.as_str()),
            Some("节点提示词")
        );
        assert_eq!(
            restored.sessions[session].config,
            Document::parse(&toml)
                .unwrap()
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.sessions.iter())
                .find(|entry| entry.thread == restored.sessions[session].threads[0].id)
                .unwrap()
                .config
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn provider_debug_never_prints_api_keys() {
        let mut web = crate::websearch::WebProvider::new(1, crate::websearch::WebKind::Search);
        web.api_key = "debug-web-secret".into();
        assert!(!format!("{web:?}").contains("debug-web-secret"));
        let mut voice = crate::voice::VoiceProvider::new(2);
        voice.api_key = "debug-voice-secret".into();
        assert!(!format!("{voice:?}").contains("debug-voice-secret"));
        let mut image = crate::vision::ImageProvider::new(3);
        image.api_key = "debug-image-secret".into();
        assert!(!format!("{image:?}").contains("debug-image-secret"));
        let mut doc = DocProvider::new(4);
        doc.api_key = "debug-doc-secret".into();
        assert!(!format!("{doc:?}").contains("debug-doc-secret"));
        let mut mcp = crate::mcp::McpServer::new(5);
        mcp.bearer = "debug-mcp-secret".into();
        assert!(!format!("{mcp:?}").contains("debug-mcp-secret"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn prompt_and_review_settings_round_trip_and_unknown_routes_are_rejected() {
        use crate::prompts::Prompt;
        let (mut book, session, _) = configured_book();
        let mut models = test_catalog();
        models[0].key.provider = "https://review.example.test/v1".into();
        models[1].key.provider = "https://example.test/v1".into();
        let primary = &models[1];
        let reviewer = &models[0];
        book.sessions[session].config.select_model(primary);
        for model in [primary, reviewer] {
            if book.model_provider(&model.key.provider).is_none() {
                book.model_providers.push(ModelProviderSettings {
                    base: model.key.provider.clone(),
                    api_key: String::new(),
                });
            }
            let same_endpoint = models
                .iter()
                .filter(|entry| entry.key.provider == model.key.provider)
                .cloned()
                .collect::<Vec<_>>();
            book.cache_models(&model.key.provider, &same_endpoint);
        }
        let mut proposal = Document::from_book(&book);
        let root_id = book.sessions[session].threads[0].id;
        let config = &mut proposal.workspaces[1]
            .sessions
            .iter_mut()
            .find(|e| e.thread == root_id)
            .unwrap()
            .config;
        config.review_model = Some(crate::provider::ModelKey::new(
            &reviewer.key.provider,
            "not-discovered",
        ));
        assert!(proposal.validate(&book).is_err());
        let config = &mut proposal.workspaces[1]
            .sessions
            .iter_mut()
            .find(|e| e.thread == root_id)
            .unwrap()
            .config;
        config.review_model = Some(reviewer.key.clone());
        proposal
            .prompts
            .set(Prompt::Conversation, "Keep replies short.");
        let text = proposal.to_toml().unwrap();
        assert_eq!(book.prompts.get(Prompt::Conversation), "");
        Document::parse(&text).unwrap().apply(&mut book).unwrap();
        assert_eq!(
            book.prompts.get(Prompt::Conversation),
            "Keep replies short."
        );
        assert_eq!(
            book.sessions[session].config.review_model.as_ref(),
            Some(&reviewer.key)
        );
        assert!(Document::parse("[prompts]\nnonexistent = 'ignored?'").is_err());
        let mut bad = Document::from_book(&book);
        bad.prompts.set(Prompt::ConfigAssistant, "\0");
        assert!(bad.apply(&mut book).is_err());
        assert_eq!(
            book.prompts.get(Prompt::ConfigAssistant),
            Prompt::ConfigAssistant.default_text()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn apply_updates_values_without_creating_or_deleting_structure() {
        let (book, session, node) = configured_book();
        let mut document = Document::from_book(&book);
        document.ui.font_size = 19.;
        for workspace in &mut document.workspaces {
            for entry in &mut workspace.nodes {
                if entry.id == node {
                    entry.prompt = "新的节点提示词".into();
                    entry.folder = "./crates//core/./".into();
                }
            }
        }
        let toml = document.to_toml().unwrap();
        let mut updated = book;
        Document::parse(&toml).unwrap().apply(&mut updated).unwrap();
        assert_eq!(updated.font_size, 19.);
        assert_eq!(
            updated.node(1, Some(node)).map(|node| node.prompt.as_str()),
            Some("新的节点提示词")
        );
        assert_eq!(
            updated.node(1, Some(node)).map(|node| node.folder.as_str()),
            Some("crates/core")
        );
        assert_eq!(updated.sessions[session].node, Some(node));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_documents_are_rejected_without_mutation() {
        let (book, session, node) = configured_book();
        let before = serde_json::to_value(Document::from_book(&book)).unwrap();
        let mut value = serde_json::to_value(Document::from_book(&book)).unwrap();
        value["node_templates"] = serde_json::json!([{
            "name": REPO_NODE_TEMPLATE_NAME,
            "prompt": "duplicate builtin"
        }]);
        let document: Document = serde_json::from_value(value).unwrap();
        assert!(document.validate(&book).is_err());

        let mut value = serde_json::to_value(Document::from_book(&book)).unwrap();
        value["workspaces"][1]["nodes"][0]["folder"] = serde_json::json!("/abs");
        let document: Document = serde_json::from_value(value).unwrap();
        assert!(document.validate(&book).is_err());

        let mut value = serde_json::to_value(Document::from_book(&book)).unwrap();
        value["workspaces"][1]["sessions"][0]["thread"] = serde_json::json!(9999);
        let document: Document = serde_json::from_value(value).unwrap();
        assert!(document.validate(&book).is_err());

        let mut value = serde_json::to_value(Document::from_book(&book)).unwrap();
        value["workspaces"][1]["nodes"][0]["prompt"] = serde_json::json!(" ");
        let document: Document = serde_json::from_value(value).unwrap();
        assert!(document.validate(&book).is_err());

        assert_eq!(
            serde_json::to_value(Document::from_book(&book)).unwrap(),
            before
        );
        assert_eq!(book.sessions[session].node, Some(node));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn config_cannot_promote_a_subagent_above_its_parent() {
        let mut book = Book::demo(&["one"]);
        let mut store = session_store::memory();
        let child = book
            .delegate(
                0,
                "child".into(),
                crate::ai_config::Permission::ChatOnly,
                |_| false,
                &mut *store,
            )
            .unwrap();
        let mut document = Document::from_book(&book);
        let entry = document
            .workspaces
            .iter_mut()
            .flat_map(|workspace| workspace.sessions.iter_mut())
            .find(|entry| entry.thread == book.sessions[child].threads[0].id)
            .unwrap();
        entry.config.permission = crate::ai_config::Permission::FullControl;
        document.apply(&mut book).unwrap();
        assert_eq!(
            book.sessions[child].config.permission,
            crate::ai_config::Permission::ChatOnly
        );
    }
}
