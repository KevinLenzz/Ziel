use std::path::{Component, Path, PathBuf};

use super::*;
use crate::adapter_editor::AdapterScript;

impl ToolArgs {
    pub fn into_action(self) -> Result<Action, String> {
        let action = self.action.trim().to_ascii_lowercase();
        match action.as_str() {
            "list" => Ok(Action::List),
            "read" | "inspect" => Ok(Action::Read {
                pane: self.pane,
                max_chars: self
                    .max_chars
                    .unwrap_or(DEFAULT_READ_CHARS)
                    .clamp(500, MAX_READ_CHARS),
            }),
            "input" | "type" | "write" | "execute" => {
                let text = self
                    .text
                    .ok_or_else(|| "input 需要 text（要输入终端的内容）".to_owned())?;
                if text.len() > MAX_INPUT_BYTES {
                    return Err(format!("input 文本过长（最多 {MAX_INPUT_BYTES} 字节）"));
                }
                Ok(Action::Input {
                    pane: self.pane,
                    text,
                    submit: self.submit.unwrap_or(true),
                })
            }
            "open" | "create" => Ok(Action::Open {
                view: self.view_spec()?,
                target: self.target,
                placement: self.placement()?,
            }),
            "close" | "delete" => Ok(Action::Close { pane: self.pane }),
            "set_view" | "update" | "change" => Ok(Action::SetView {
                pane: self.pane,
                view: self.view_spec()?,
            }),
            "focus" => Ok(Action::Focus { pane: self.pane }),
            "move" | "arrange" => {
                let pane = self
                    .pane
                    .ok_or_else(|| "move 需要 pane（要移动的标签页 id）".to_owned())?;
                let target = self
                    .target
                    .ok_or_else(|| "move 需要 target（目标标签页 id）".to_owned())?;
                Ok(Action::Move {
                    pane,
                    target,
                    direction: self.move_direction()?,
                })
            }
            other => Err(format!(
                "未知 action「{other}」；可用 list/read/input/open/close/set_view/focus/move"
            )),
        }
    }

    fn view_spec(&self) -> Result<ViewSpec, String> {
        let view = self
            .view
            .as_deref()
            .ok_or_else(|| "该 action 需要 view".to_owned())?
            .trim()
            .to_ascii_lowercase();
        match view.as_str() {
            "diff" => Ok(ViewSpec::Diff),
            "usage" => Ok(ViewSpec::Usage),
            "terminal" | "term" => Ok(ViewSpec::Terminal),
            "files" | "file-tree" | "tree" => Ok(ViewSpec::Files),
            "markdown" | "md" => Ok(ViewSpec::Markdown(self.relative_path()?)),
            "editor" | "code" | "text" => Ok(ViewSpec::Editor(self.relative_path()?)),
            "guide" => Ok(ViewSpec::Guide(self.guide()?)),
            "web-guide" => Ok(ViewSpec::Guide(Guide::Web)),
            "voice-guide" => Ok(ViewSpec::Guide(Guide::Voice)),
            "image-guide" => Ok(ViewSpec::Guide(Guide::Image)),
            "doc-guide" => Ok(ViewSpec::Guide(Guide::Document)),
            "adapter" | "adapter-script" | "script" => {
                let kind = self
                    .adapter
                    .as_deref()
                    .ok_or_else(|| {
                        "adapter 视图需要 adapter（web/voice/image/document）".to_owned()
                    })?
                    .trim()
                    .to_ascii_lowercase();
                let id = self
                    .adapter_id
                    .ok_or_else(|| "adapter 视图需要 adapter_id".to_owned())?;
                let script = match kind.as_str() {
                    "web" | "search" => AdapterScript::Web(id),
                    "voice" | "speech" => AdapterScript::Voice(id),
                    "image" | "vision" => AdapterScript::Image(id),
                    "document" | "doc" | "docs" => AdapterScript::Document(id),
                    other => {
                        return Err(format!(
                            "未知 adapter 类型「{other}」；可用 web/voice/image/document"
                        ));
                    }
                };
                Ok(ViewSpec::Adapter(script))
            }
            "conversation" | "chat" => {
                Err("主对话视图受保护：不能通过 open/set_view 新增、替换或移除".into())
            }
            other => Err(format!(
                "未知 view「{other}」；可用 diff/usage/terminal/files/markdown/editor/guide/adapter"
            )),
        }
    }

    fn relative_path(&self) -> Result<PathBuf, String> {
        let raw = self
            .path
            .as_deref()
            .ok_or_else(|| "markdown/editor 视图需要 path（工作区内相对路径）".to_owned())?
            .trim();
        let path = Path::new(raw);
        if raw.is_empty()
            || path.is_absolute()
            || path.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err("path 必须是工作区内的相对路径，且不能包含 ..".into());
        }
        Ok(path.to_path_buf())
    }

    fn guide(&self) -> Result<Guide, String> {
        match self
            .guide
            .as_deref()
            .ok_or_else(|| "guide 视图需要 guide（web/voice/image/doc）".to_owned())?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "web" | "search" => Ok(Guide::Web),
            "voice" | "speech" => Ok(Guide::Voice),
            "image" | "vision" => Ok(Guide::Image),
            "doc" | "document" | "docs" => Ok(Guide::Document),
            other => Err(format!("未知 guide「{other}」；可用 web/voice/image/doc")),
        }
    }

    fn placement(&self) -> Result<Placement, String> {
        match self
            .placement
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            None if self.direction.is_none() => Ok(Placement::Auto),
            None => Ok(Placement::Split(self.direction()?)),
            Some("auto") => Ok(Placement::Auto),
            Some("tab") | Some("append") => Ok(Placement::Tab),
            Some("split") => Ok(Placement::Split(
                self.direction
                    .as_deref()
                    .map_or(Ok(Direction::Right), parse_direction)?,
            )),
            Some(other) => Err(format!("未知 placement「{other}」；可用 auto/tab/split")),
        }
    }

    fn direction(&self) -> Result<Direction, String> {
        self.direction
            .as_deref()
            .ok_or_else(|| "分屏需要 direction（left/right/up/down）".to_owned())
            .and_then(parse_direction)
    }

    fn move_direction(&self) -> Result<Option<Direction>, String> {
        match self
            .placement
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("tab") | Some("append") => Ok(None),
            Some("split") => Ok(Some(
                self.direction
                    .as_deref()
                    .map_or(Ok(Direction::Right), parse_direction)?,
            )),
            None => match self.direction.as_deref() {
                Some(direction) => Ok(Some(parse_direction(direction)?)),
                None => Ok(None),
            },
            Some(other) => Err(format!("未知 placement「{other}」；move 可用 tab/split")),
        }
    }
}

fn parse_direction(value: &str) -> Result<Direction, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Ok(Direction::Left),
        "right" => Ok(Direction::Right),
        "up" | "above" => Ok(Direction::Up),
        "down" | "below" => Ok(Direction::Down),
        other => Err(format!("未知方向「{other}」；可用 left/right/up/down")),
    }
}
