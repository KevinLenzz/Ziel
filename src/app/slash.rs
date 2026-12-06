//! Inline `/` picker above the composer.
//!
//! The picker is a thin view over existing harness actions: compaction, model
//! switching, permissions, workspace files, and skills all call the same state
//! paths as the GUI controls. It never keeps a second copy of the selection.

use super::super::*;
use crate::ai_config::Permission;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Commands,
    Models,
    Skills,
    Files,
    Permissions,
}

#[derive(Default)]
pub(crate) struct State {
    mode: Mode,
    query: String,
    selected: usize,
    token: String,
}

#[derive(Clone)]
struct SlashOption {
    title: String,
    subtitle: String,
    action: Action,
}

#[derive(Clone)]
enum Action {
    Compact,
    ModelMode,
    SkillMode,
    FileMode,
    PermissionMode,
    Stop,
    New,
    Clear,
    Help,
    SelectModel(crate::provider::ModelKey),
    SelectPermission(Permission),
    SelectSkill(String),
    SelectFile(String),
    PickFile,
    Unavailable(String),
}

struct Token<'a> {
    start: usize,
    mode: Mode,
    query: &'a str,
    raw: &'a str,
}

/// Only the final whitespace-delimited token is considered. This keeps the
/// picker out of normal prose that happens to contain a slash and makes the
/// inline replacement unambiguous.
fn token(draft: &str) -> Option<Token<'_>> {
    // Only the last line can host an inline command. `trim_end_matches(' ')`
    // preserves a real newline so Shift+Enter closes the picker.
    let trimmed = draft.trim_end_matches(' ');
    if trimmed.ends_with('\n') {
        return None;
    }
    let line_start = trimmed.rfind('\n').map_or(0, |index| index + 1);
    let line = trimmed.get(line_start..)?;
    let slash = line
        .match_indices('/')
        .filter(|(index, _)| {
            *index == 0
                || line[..*index]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace)
        })
        .map(|(index, _)| index)
        .next_back()?;
    let start = line_start + slash;
    let raw = trimmed.get(start..)?;
    if raw.contains('\n') {
        return None;
    }
    let rest = &raw[1..];
    let (word, query) = rest.split_once(' ').unwrap_or((rest, ""));
    let mode = match word {
        "model" => Mode::Models,
        "skills" => Mode::Skills,
        "file" => Mode::Files,
        "permissions" => Mode::Permissions,
        _ => Mode::Commands,
    };
    Some(Token {
        start,
        mode,
        query,
        raw,
    })
}

impl Harness {
    pub(crate) fn sync_slash(&mut self) {
        let Some(found) = token(&self.draft) else {
            self.controls.slash = None;
            return;
        };
        let state = self.controls.slash.get_or_insert_with(State::default);
        if state.token != found.raw {
            state.mode = found.mode;
            state.query = found.query.to_owned();
            state.selected = 0;
            state.token = found.raw.to_owned();
        }
    }

    pub(crate) fn slash_active(&self) -> bool {
        self.controls.slash.is_some()
    }

    /// Draws the horizontal card strip. Returns true while it is open so the
    /// composer can reserve its height. Keys are consumed here, before the
    /// multiline editor sees Enter or the arrow keys.
    pub(crate) fn slash_cards(&mut self, ui: &mut egui::Ui, art: &Art<'_>) -> bool {
        self.sync_slash();
        let (mode, query, state_selected) = {
            let Some(state) = &self.controls.slash else {
                return false;
            };
            (state.mode, state.query.clone(), state.selected)
        };
        let mut options = self.slash_options(mode, &query);
        if options.is_empty() {
            options.push(SlashOption {
                title: "没有匹配项".into(),
                subtitle: "继续输入以筛选命令、文件或 skill".into(),
                action: Action::Unavailable("没有匹配项".into()),
            });
        }
        let mut selected = state_selected.min(options.len().saturating_sub(1));
        let mut chosen = None;
        let mut dismiss = false;
        let mut move_by = 0isize;
        if self.draft_focused {
            ui.input_mut(|input| {
                for event in &input.events {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    else {
                        continue;
                    };
                    match key {
                        egui::Key::ArrowUp => move_by = -1,
                        egui::Key::ArrowDown => move_by = 1,
                        egui::Key::Enter if !modifiers.shift => chosen = Some(selected),
                        egui::Key::Tab => chosen = Some(selected),
                        egui::Key::Escape => dismiss = true,
                        _ => {}
                    }
                }
                input.events.retain(|event| {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    else {
                        return true;
                    };
                    !matches!(
                        key,
                        egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::Tab
                            | egui::Key::Escape
                    ) && !(*key == egui::Key::Enter && !modifiers.shift)
                });
            });
        }
        if move_by != 0 {
            selected = (selected as isize + move_by)
                .clamp(0, options.len().saturating_sub(1) as isize) as usize;
            if let Some(state) = &mut self.controls.slash {
                state.selected = selected;
            }
        }
        if dismiss {
            self.remove_slash_token();
            ui.ctx().request_repaint();
            return false;
        }

        let height = 78. * art.scale;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                egui::ScrollArea::horizontal()
                    .id_salt("slash-cards")
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, option) in options.iter().enumerate() {
                                if slash_card(ui, art, option, index == selected) {
                                    chosen = Some(index);
                                }
                            }
                        });
                    });
            },
        );
        if let Some(index) = chosen {
            let action = options[index].action.clone();
            self.execute_slash(action, ui.ctx());
            ui.ctx().request_repaint();
        }
        true
    }

    fn slash_options(&mut self, mode: Mode, query: &str) -> Vec<SlashOption> {
        let query = query.trim().to_ascii_lowercase();
        match mode {
            Mode::Commands => command_options(&query),
            Mode::Models => self
                .controls
                .catalog
                .iter()
                .filter(|model| {
                    query.is_empty()
                        || model.label.to_ascii_lowercase().contains(&query)
                        || model.vendor.to_ascii_lowercase().contains(&query)
                        || model.key.model.to_ascii_lowercase().contains(&query)
                })
                .take(200)
                .map(|model| SlashOption {
                    title: model.label.clone(),
                    subtitle: format!("{} / {}", model.vendor, model.key.model),
                    action: Action::SelectModel(model.key.clone()),
                })
                .collect(),
            Mode::Skills => crate::skills::all(&self.book.prompts, &self.book.local_skills)
                .into_iter()
                .filter(|skill| {
                    query.is_empty()
                        || skill.name.to_ascii_lowercase().contains(&query)
                        || skill.summary.to_ascii_lowercase().contains(&query)
                })
                .map(|skill| SlashOption {
                    title: format!(
                        "{}{}",
                        skill.name,
                        if skill.builtin { "" } else { " · 本地" }
                    ),
                    subtitle: skill.summary.clone(),
                    action: Action::SelectSkill(skill.name),
                })
                .collect(),
            Mode::Permissions => [
                Permission::ChatOnly,
                Permission::Plan,
                Permission::AcceptEdits,
                Permission::Auto,
                Permission::FullControl,
            ]
            .into_iter()
            .filter(|permission| {
                query.is_empty() || permission.label().to_ascii_lowercase().contains(&query)
            })
            .map(|permission| SlashOption {
                title: permission.label().into(),
                subtitle: "设置当前会话的工具权限".into(),
                action: Action::SelectPermission(permission),
            })
            .collect(),
            Mode::Files => self.file_options(&query),
        }
    }

    fn file_options(&mut self, query: &str) -> Vec<SlashOption> {
        let Some(root) = self.workspace_root(self.selected) else {
            return vec![SlashOption {
                title: "选择本地文件".into(),
                subtitle: "当前会话没有工作区目录；打开系统/浏览器文件选择器".into(),
                action: Action::PickFile,
            }];
        };
        self.ensure_file_tree(&root);
        let Some(Ok(tree)) = self.controls.file_trees.get(&root) else {
            return vec![SlashOption {
                title: "选择本地文件".into(),
                subtitle: "无法读取工作区文件树；打开系统/浏览器文件选择器".into(),
                action: Action::PickFile,
            }];
        };
        let mut files = Vec::new();
        collect_files(tree, &mut files, 2000);
        files.sort();
        files
            .into_iter()
            .filter(|path| query.is_empty() || path.to_ascii_lowercase().contains(query))
            .take(200)
            .map(|path| SlashOption {
                title: path.clone(),
                subtitle: "附加到本轮消息".into(),
                action: Action::SelectFile(path),
            })
            .collect()
    }

    fn execute_slash(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Compact => {
                self.remove_slash_token();
                self.compact_context();
            }
            Action::ModelMode => self.set_slash_mode("/model "),
            Action::SkillMode => self.set_slash_mode("/skills "),
            Action::FileMode => {
                // Web and sessions without a workspace root cannot enumerate
                // local paths, so reuse the browser/native file picker instead
                // of showing an empty card strip.
                if cfg!(target_arch = "wasm32") || self.workspace_root(self.selected).is_none() {
                    self.remove_slash_token();
                    self.pick_attachments(ctx);
                } else {
                    self.set_slash_mode("/file ");
                }
            }
            Action::PermissionMode => self.set_slash_mode("/permissions "),
            Action::Stop => {
                self.remove_slash_token();
                let thread = self.active_thread();
                self.stop_pending(self.selected, thread, ctx);
            }
            Action::New => {
                self.remove_slash_token();
                let session = &self.book.sessions[self.selected];
                let (workspace, node) = (session.workspace, session.node);
                match node {
                    Some(node) => self.open_new_session_in_node(workspace, node),
                    None => self.open_new_session(workspace),
                }
            }
            Action::Clear => {
                self.draft.clear();
                self.controls.slash = None;
            }
            Action::Help => {
                self.remove_slash_token();
                self.status =
                    "命令：/compact /model /skills /file /permissions /stop /new /clear".into();
            }
            Action::SelectModel(key) => {
                self.remove_slash_token();
                self.change_session_model(self.selected, &key);
            }
            Action::SelectPermission(permission) => {
                self.remove_slash_token();
                let session = &mut self.book.sessions[self.selected];
                let before = session.config.permission;
                session.config.permission = if session.parent.is_some() {
                    session.config.permission.delegated(permission)
                } else {
                    permission
                };
                let changed = session.config.permission != before;
                if changed {
                    self.persist_sessions();
                }
            }
            Action::SelectSkill(name) => {
                self.remove_slash_token();
                let thread = self.active_thread();
                let list = self.controls.selected_skills.entry(thread).or_default();
                if !list.iter().any(|item| item == &name) {
                    list.push(name);
                }
            }
            Action::SelectFile(path) => {
                self.remove_slash_token();
                self.attach_workspace_file(&path);
            }
            Action::PickFile => {
                self.remove_slash_token();
                self.pick_attachments(ctx);
            }
            Action::Unavailable(message) => {
                self.status = message.into();
            }
        }
        self.focus_composer = true;
        ctx.request_repaint();
    }

    fn set_slash_mode(&mut self, replacement: &str) {
        let Some(found) = token(&self.draft) else {
            return;
        };
        let before = self.draft[..found.start].trim_end();
        self.draft = if before.is_empty() {
            replacement.to_owned()
        } else {
            format!("{before} {replacement}")
        };
        self.controls.slash = None;
        self.focus_composer = true;
    }

    fn remove_slash_token(&mut self) {
        let Some(found) = token(&self.draft) else {
            self.controls.slash = None;
            return;
        };
        self.draft.truncate(found.start);
        self.draft = self.draft.trim_end().to_owned();
        self.controls.slash = None;
    }

    /// Shared with GUI `/model` picker; the GUI config menu calls the same
    /// `select_model` plus `after_model_switch` path.
    pub(crate) fn change_session_model(&mut self, index: usize, key: &crate::provider::ModelKey) {
        let Some(model) = self
            .controls
            .catalog
            .iter()
            .find(|model| &model.key == key)
            .cloned()
        else {
            self.status = "所选模型不在当前目录中".into();
            return;
        };
        let old_window = self.book.sessions[index]
            .config
            .selected_model(&self.controls.catalog)
            .and_then(|model| model.capabilities.context_window);
        let new_window = model.capabilities.context_window;
        self.book.sessions[index].config.select_model(&model);
        self.persist_sessions();
        self.after_model_switch(index, old_window, new_window);
    }

    pub(crate) fn attach_workspace_file(&mut self, path: &str) {
        let lang = self.book.language;
        let Some(root) = self.workspace_root(self.selected) else {
            self.status = "当前会话没有工作区目录".into();
            return;
        };
        let attachment = match crate::attachments::load_workspace_file(&root, path) {
            Ok(attachment) => attachment,
            Err(error) => {
                self.status = Notice::Error(i18n::attachment_error(lang, &error).into());
                return;
            }
        };
        let thread = self.active_thread();
        let list = self.controls.attachments.entry(thread).or_default();
        if list.len() >= crate::attachments::MAX_FILES {
            self.status = Notice::Error(
                format!("一次最多附加 {} 个文件", crate::attachments::MAX_FILES).into(),
            );
            return;
        }
        if list
            .iter()
            .any(|item| item.name == attachment.name && item.bytes == attachment.bytes)
        {
            return;
        }
        list.push(attachment);
        self.status = "已附加工作区文件".into();
    }
}

fn collect_files(node: &crate::file_tree::FileNode, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    if !node.is_dir && !node.path.is_empty() {
        out.push(node.path.clone());
    }
    for child in &node.children {
        collect_files(child, out, limit);
    }
}

fn command_options(query: &str) -> Vec<SlashOption> {
    let commands = [
        ("/compact", "压缩较早上下文，保留最近对话", Action::Compact),
        ("/model", "切换当前会话模型", Action::ModelMode),
        ("/skills", "选择一个 skill 用于本轮", Action::SkillMode),
        ("/file", "附加工作区文件", Action::FileMode),
        ("/permissions", "设置工具权限", Action::PermissionMode),
        ("/stop", "停止当前回复", Action::Stop),
        ("/new", "新建会话", Action::New),
        ("/clear", "清空输入框", Action::Clear),
        ("/help", "列出命令", Action::Help),
    ];
    let matching: Vec<SlashOption> = commands
        .iter()
        .filter(|(name, summary, _)| {
            query.is_empty()
                || name.to_ascii_lowercase().contains(query)
                || summary.to_ascii_lowercase().contains(query)
        })
        .map(|(name, summary, action)| SlashOption {
            title: (*name).into(),
            subtitle: (*summary).into(),
            action: action.clone(),
        })
        .collect();
    if matching.is_empty() {
        commands
            .iter()
            .map(|(name, summary, action)| SlashOption {
                title: (*name).into(),
                subtitle: (*summary).into(),
                action: action.clone(),
            })
            .collect()
    } else {
        matching
    }
}

fn slash_card(ui: &mut egui::Ui, art: &Art<'_>, option: &SlashOption, selected: bool) -> bool {
    let size = egui::vec2(220. * art.scale, 64. * art.scale);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let corner = egui::CornerRadius::same((6. * art.scale) as u8);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, corner, art.colors.sidebar);
    painter.rect_stroke(
        rect,
        corner,
        egui::Stroke::new(
            if selected { 2. } else { 1. } * art.scale,
            if selected {
                art.colors.accent_secondary
            } else {
                art.colors.divider
            },
        ),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(8. * art.scale);
    painter.text(
        inner.left_top(),
        egui::Align2::LEFT_TOP,
        &option.title,
        egui::FontId::proportional(15. * art.font_scale),
        art.colors.ink,
    );
    painter.text(
        egui::pos2(inner.left(), inner.top() + 22. * art.scale),
        egui::Align2::LEFT_TOP,
        &option.subtitle,
        egui::FontId::proportional(12. * art.font_scale),
        art.colors.muted,
    );
    let label = format!("{} {}", option.title, option.subtitle);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn slash_token_tracks_only_the_last_line_and_command_mode() {
        let model = token("/model").expect("model token");
        assert_eq!(
            (model.start, model.mode, model.query),
            (0, Mode::Models, "")
        );
        let file = token("please /file src").expect("file token");
        assert_eq!(file.start, 7);
        assert_eq!(file.mode, Mode::Files);
        assert_eq!(file.query, "src");
        assert!(token("plain text /").is_some());
        assert!(token("line\n/model").is_some());
        assert!(token("line\n").is_none());
        assert!(token("/model\nnext").is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn command_options_are_filterable_and_always_non_empty() {
        let compact = command_options("comp");
        assert_eq!(compact.len(), 1);
        assert_eq!(compact[0].title, "/compact");
        assert!(!command_options("definitely missing").is_empty());
    }
}
