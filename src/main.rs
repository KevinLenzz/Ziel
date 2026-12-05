mod a11y;
#[cfg(target_arch = "wasm32")]
mod a11y_web;
mod adapter;
mod adapter_editor;
mod adapter_ui;
mod agent_runtime;
mod ai_config;
mod attachment_flow;
mod attachments;
mod clipboard;
mod code_block;
mod config_doc;
mod config_file;
mod config_ui;
mod conversation;
mod desktop;
mod documents;
mod editor;
mod file_tree;
mod i18n;
mod icons;
mod image_output;
mod keymap;
mod layout;
mod layout_ui;
mod markdown;
mod marker_rail;
mod math;
mod mermaid;
mod message_queue;
mod pair_export;
mod pane_control;
mod panes;
mod prompt_ui;
mod prompts;
mod provider;
mod provider_files;
mod provider_transport;
mod queue_ui;
mod reasoning;
mod reply_meta;

mod session_jobs;
mod session_status;
mod session_store;
mod session_ui;
mod session_worktree;
mod sessions;
mod sidebar_motion;
mod skills;
mod terminal;
mod text_overlay;
mod theme;
mod vision;
mod voice;
#[cfg(target_arch = "wasm32")]
mod web;
mod websearch;
mod widgets;
#[cfg(not(target_arch = "wasm32"))]
mod window_controls;
mod workspace_context;
mod workspace_tools;

use std::path::PathBuf;

#[cfg(test)]
use ai_config::AiConfig;
use conversation::{Conversation, Pair, PairAction};
use egui_commonmark::CommonMarkCache;
use egui_dock::widgets::tab_viewer::OnCloseResponse;
use egui_dock::{AllowedSplits, DockArea, Style as DockStyle, TabViewer};
use egui_ltreeview::{Action as TreeAction, NodeBuilder, TreeView};
use i18n::Key;
use keymap::Action as Shortcut;
use panes::{Direction, Pane, PaneContent, PaneTree};
use session_status::{LlmConnection, Outcome, TaskStatus};
use session_store::SessionStore;
use session_ui::{Dialog, SessionControls};
use sessions::{Book, CHAT_CONTAINER};
use sidebar_motion::SidebarMotion;

use std::{
    borrow::Cow,
    collections::HashMap,
    io,
    path::Path,
    sync::{Arc, mpsc},
};

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetText,
};

#[cfg(not(target_arch = "wasm32"))]
const SIZE: [f32; 2] = [1299.0, 869.0];
const QUESTION: &str = "为什么我....";
const ANSWER: &str = "你看到的 Increased Range 和 Freeze 这两个词，不是 GTNH 匠魂弩的强化——它们是另一种东西：Enhanced Ender Pearl（强化末影珍珠）的词缀效果。";
const CHAT_NAMES: [&str; 4] = [
    "Questions About Code",
    "Education",
    "Painting House",
    "如何打开电脑麦克风",
];
const DEMO_CHAT_TASKS: [TaskStatus; CHAT_NAMES.len()] = [
    TaskStatus::Completed {
        outcome: Outcome::Success,
        seen: true,
    },
    TaskStatus::Completed {
        outcome: Outcome::Success,
        seen: false,
    },
    TaskStatus::Completed {
        outcome: Outcome::Failure,
        seen: true,
    },
    TaskStatus::Working,
];

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_min_inner_size([650.0, 435.0])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "Ziel",
        options,
        Box::new(|cc| Ok(Box::new(Harness::open(&cc.egui_ctx)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::launch();
}

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Tektur".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/Tektur.ttf"
        ))),
    );
    let family = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    family.insert(0, "Tektur".into());
    #[cfg(not(target_arch = "wasm32"))]
    let yahei = std::env::var_os("ZIEL_YAHEI_FONT")
        .map(|path| (PathBuf::from(path), 0))
        .or_else(system_chinese_font);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((path, index)) = yahei.filter(|(path, _)| path.is_file())
        && let Ok(bytes) = std::fs::read(path)
    {
        fonts.font_data.insert(
            "Chinese".into(),
            Arc::new(egui::FontData {
                index,
                ..egui::FontData::from_owned(bytes)
            }),
        );
        family.insert(1, "Chinese".into());
    }
    fonts
}

#[cfg(not(target_arch = "wasm32"))]
fn system_chinese_font() -> Option<(PathBuf, u32)> {
    #[cfg(target_os = "windows")]
    {
        let path = PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts/msyh.ttc");
        return Some((path, 0));
    }
    #[cfg(not(target_os = "windows"))]
    for (pattern, family) in [
        ("Microsoft YaHei", "Microsoft YaHei"),
        ("Noto Sans CJK SC", "Noto Sans CJK SC"),
    ] {
        let output = std::process::Command::new("fc-match")
            .args(["-f", "%{family}\n%{file}\n%{index}", pattern])
            .output()
            .ok()?;
        let value = String::from_utf8_lossy(&output.stdout);
        let mut lines = value.lines();
        if lines
            .next()?
            .split(',')
            .any(|name| name.eq_ignore_ascii_case(family))
        {
            return Some((
                PathBuf::from(lines.next()?),
                lines.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            ));
        }
    }
    #[cfg(not(target_os = "windows"))]
    None
}

pub(crate) use theme::Palette;
#[cfg(test)]
pub(crate) use theme::app_visuals;

/// Comfortable type and spacing for default-styled surfaces (more view, dialogs,
/// popup lists) so they read at the app's scale instead of egui's cramped defaults.
fn roomy_style(style: &mut egui::Style, scale: f32) {
    style.spacing.item_spacing = egui::vec2(10., 9.) * scale;
    style.spacing.button_padding = egui::vec2(12., 7.) * scale;
    style.spacing.indent = 20. * scale;
    style.spacing.extra_text_line_spacing = 4. * scale;
    // Text sizes follow the app-wide UI font setting, never the window scale.
    // The style we inherited carries that setting in its Body size.
    let font_scale = theme::font_scale_from_style(style);
    theme::text_styles(style, font_scale);
    theme::quiet_debug_overlays(style);
}

fn show_menu<R>(
    response: &egui::Response,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    styled_menu(egui::Popup::menu(response), scale, add_contents)
}

fn show_context_menu<R>(
    response: &egui::Response,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    styled_context_menu(response, false, scale, add_contents)
}

/// Like [`show_context_menu`], but `force_open` opens it on a frame where the
/// response itself did not observe the secondary click (the tree node owns it).
fn styled_context_menu<R>(
    response: &egui::Response,
    force_open: bool,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let popup = egui::Popup::context_menu(response);
    let popup = if force_open {
        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        popup
    };
    styled_menu(popup, scale, add_contents)
}

fn styled_menu<R>(
    popup: egui::Popup,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    popup
        .style(egui::style::StyleModifier::new(move |style| {
            roomy_style(style, scale);
            style.spacing.button_padding = egui::vec2(10., 6.) * scale;
            style.spacing.item_spacing.y = 4. * scale;
        }))
        .show(|ui| {
            let result = ui.scope(add_contents);
            if let Some(pointer) = result.response.hover_pos() {
                let row_height = ui.text_style_height(&egui::TextStyle::Button)
                    + ui.spacing().extra_text_line_spacing
                    + ui.spacing().button_padding.y * 2.
                    + ui.spacing().item_spacing.y;
                let content = result.response.rect;
                let index = ((pointer.y - content.top()) / row_height).floor();
                let row = Rect::from_min_size(
                    Pos2::new(content.left(), content.top() + index * row_height),
                    Vec2::new(content.width(), row_height),
                )
                .intersect(content)
                .shrink(1.);
                if row.height() > 4. {
                    ui.painter().rect_stroke(
                        row,
                        5,
                        Stroke::new(2., ui.visuals().text_color()),
                        StrokeKind::Inside,
                    );
                }
            }
            result.inner
        })
}

struct Art<'a> {
    origin: Pos2,
    scale: f32,
    /// User-configurable UI font multiplier. Kept separate from `scale` so
    /// resizing the window never changes text size.
    font_scale: f32,
    colors: Palette,
    textures: &'a HashMap<&'static str, egui::TextureHandle>,
}

type Bounds = [f32; 4];
const ICON_GLYPH_RATIO: f32 = 0.75;
impl Art<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }
    fn rect(&self, [x, y, w, h]: Bounds) -> Rect {
        Rect::from_min_size(self.at(x, y), Vec2::new(w, h) * self.scale)
    }
    fn radius(&self, value: f32) -> u8 {
        (value * self.scale).round() as u8
    }
    /// Sidebar row height that keeps room for the fixed UI font when a narrow
    /// window shrinks the layout scale below the text's line height.
    fn sidebar_row_height(&self, design_height: f32) -> f32 {
        (design_height * self.scale)
            .max(theme::Typography::default().sidebar_title * self.font_scale * 1.45)
    }
    /// Dock tab height with the same font-aware minimum.
    fn tab_bar_height(&self) -> f32 {
        (26. * self.scale).max(theme::Typography::default().body * self.font_scale * 1.45)
    }
    /// Profile footer height that keeps the 36-point "User" label readable when
    /// a narrow window would otherwise shrink the footer below the text.
    fn profile_footer_height(&self) -> f32 {
        (79. * self.scale).max(36. * self.font_scale * 1.5)
    }
    fn round(&self, ui: &egui::Ui, b: Bounds, r: f32, color: Color32) {
        ui.painter()
            .rect_filled(self.rect(b), self.radius(r), color);
    }
    fn widget_image(&self, name: &str, size: f32) -> egui::Image<'_> {
        egui::Image::new((self.textures[name].id(), Vec2::splat(size * self.scale)))
    }
    fn widget_icon(&self, name: &str) -> egui::Image<'_> {
        self.widget_image(name, 24. * ICON_GLYPH_RATIO)
    }
    fn paint_icon(&self, painter: &egui::Painter, name: &str, rect: Rect) {
        let size = rect.size().min_elem().min(24. * self.scale) * ICON_GLYPH_RATIO;
        self.paint_image(
            painter,
            name,
            Rect::from_center_size(rect.center(), Vec2::splat(size)),
        );
    }
    fn icon_outline(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        painter.rect_stroke(
            rect,
            self.radius(5.),
            Stroke::new(self.scale.max(1.), color),
            StrokeKind::Inside,
        );
    }
    fn icon_feedback(&self, painter: &egui::Painter, response: &egui::Response, rect: Rect) {
        let highlighted = response.hovered() || response.has_focus();
        self.relief_shadow(painter, response, rect, self.radius(5.), highlighted);
        if highlighted {
            self.icon_outline(painter, rect, self.colors.ink);
        }
    }
    fn relief_shadow(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        rect: Rect,
        radius: u8,
        highlighted: bool,
    ) {
        let relief =
            response
                .ctx
                .animate_bool_with_time(response.id.with("relief"), highlighted, 0.18);
        if relief > 0. {
            for (direction, color) in [
                (-1., Color32::from_white_alpha(144)),
                (1., Color32::from_black_alpha(110)),
            ] {
                let shadow = egui::epaint::RectShape::stroke(
                    rect.translate(Vec2::splat(1.5 * direction * self.scale)),
                    radius,
                    Stroke::new(2. * self.scale, color.gamma_multiply(relief)),
                    StrokeKind::Middle,
                )
                .with_blur_width(3. * self.scale);
                painter.add(shadow);
            }
        }
    }
    fn sidebar_row_frame(&self, mut row: Rect) -> Rect {
        // Keep the stroke clear of the window edge without shrinking the hover area.
        row.min.x += 5. * self.scale;
        row
    }
    fn sidebar_row_feedback(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        frame: Rect,
        highlighted: bool,
        keep_outline: bool,
    ) {
        let radius = self.radius(5.);
        self.relief_shadow(painter, response, frame, radius, highlighted);
        if highlighted || keep_outline {
            painter.rect_stroke(
                frame,
                radius,
                Stroke::new(2. * self.scale, self.colors.ink),
                StrokeKind::Inside,
            );
        }
    }
    /// An overflowing hovered title scrolls left like an LED strip, looping
    /// through a gap so the full name becomes readable. The start time is keyed
    /// per row: every fresh hover restarts the strip at offset zero instead of
    /// resuming at an arbitrary global-clock position.
    fn sidebar_row_title_marquee(
        &self,
        painter: &egui::Painter,
        id: egui::Id,
        frame: Rect,
        title: &str,
        hovered: bool,
        time: f64,
    ) {
        let font =
            FontId::proportional(theme::Typography::default().sidebar_title * self.font_scale);
        let galley = painter.layout_no_wrap(title.to_owned(), font, self.colors.ink);
        let left = frame.left() + 34. * self.scale;
        let clip = painter.clip_rect();
        let avail = (clip.right() - left).max(0.);
        let y = frame.center().y - galley.size().y / 2.;
        if hovered && galley.size().x > avail && avail > 1. {
            // The offset is derived from wall-clock `time`, so the strip only
            // advances when a frame is drawn. Keep frames scheduled while the
            // marquee is visible; otherwise a stationary pointer produces no
            // input events and the text freezes until the mouse moves again.
            let ctx = painter.ctx();
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            let start_id = id.with("marquee-start");
            let start = ctx
                .data(|data| data.get_temp::<f64>(start_id))
                .unwrap_or(time);
            ctx.data_mut(|data| data.insert_temp(start_id, start));
            let gap = 32. * self.scale;
            let span = avail + gap;
            let offset = ((time - start) * 42. * self.scale as f64) as f32 % span;
            painter.galley(Pos2::new(left - offset, y), galley.clone(), self.colors.ink);
            painter.galley(Pos2::new(left - offset + span, y), galley, self.colors.ink);
        } else {
            // Leaving the row clears the start so the next hover begins at zero.
            painter
                .ctx()
                .data_mut(|data| data.remove_temp::<f64>(id.with("marquee-start")));
            painter.galley(Pos2::new(left, y), galley, self.colors.ink);
        }
    }

    fn paint_image(&self, painter: &egui::Painter, name: &str, rect: Rect) {
        let Some(texture) = self.textures.get(name) else {
            return;
        };
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    fn button(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        icon: &str,
        b: Bounds,
        tip: &str,
    ) -> egui::Response {
        let rect = self.rect(b);
        let response = ui.interact(
            rect.expand(self.scale),
            ui.scope_id().with(id),
            Sense::click(),
        );
        self.icon_feedback(ui.painter(), &response, rect);
        self.paint_icon(ui.painter(), icon, rect);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip));
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
    }
    fn flow_button(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        icon: &str,
        size: f32,
        tip: &str,
    ) -> egui::Response {
        ui.push_id(id, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::splat(size * self.scale), Sense::click());
            self.icon_feedback(ui.painter(), &response, rect);
            self.paint_icon(ui.painter(), icon, rect);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip)
            });
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip)
        })
        .inner
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Time,
    Status,
    Language,
}

const SIDEBAR_WIDTH: f32 = 282.;
const SIDEBAR_TRIGGER: i8 = 8;
const SIDEBAR_SHADOW: f32 = 24.;
const SIDEBAR_ROW_LEADING_CENTER: f32 = 19.;
/// Height of the global header (window controls, split toolbar) above the dock.
const HEADER: f32 = 42.;

#[derive(Clone, Copy)]
struct WindowLayout {
    size: Vec2,
    left: f32,
    chat_right: f32,
    /// Logical top of the pane body. `0` for the full window; a split pane below the top
    /// passes its own body top so the chat does not paint into the pane above it.
    top: f32,
}

impl WindowLayout {
    fn new(size: Vec2, sidebar_progress: f32, split_width: f32) -> Self {
        let left = SIDEBAR_WIDTH * sidebar_progress;
        Self {
            size,
            left,
            chat_right: size.x - split_width,
            top: 0.,
        }
    }

    fn in_pane(size: Vec2, left: f32, chat_right: f32, top: f32) -> Self {
        Self {
            size,
            left,
            chat_right,
            top,
        }
    }

    fn chat_width(self) -> f32 {
        self.chat_right - self.left
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComposerAction {
    Share,
    Screenshot,
    Mute,
    Mic,
    Send,
    Attach,
    AiConfig,
    Manage,
    Summary,
    Merge,
}

/// One interactive voice-input attempt. The target thread is fixed when the
/// microphone starts, so a transcript still reaches the right composer after a
/// session switch. `Stopping` and `Transcribing` are distinct because the
/// browser finishes recording asynchronously before the HTTP request starts.
enum VoiceInput {
    Idle,
    Starting {
        thread: u64,
        recording: voice::Recording,
    },
    Recording {
        thread: u64,
        recording: voice::Recording,
    },
    Stopping {
        thread: u64,
        receiver: mpsc::Receiver<Result<voice::AudioClip, String>>,
    },
    Transcribing {
        thread: u64,
        receiver: mpsc::Receiver<Result<String, voice::TranscriptionError>>,
    },
}

#[derive(Clone, Copy)]
struct ComposerButton {
    id: &'static str,
    icon: &'static str,
    tip: &'static str,
    action: ComposerAction,
}

#[derive(Clone, Copy)]
struct ComposerRail {
    height: f32,
    width: f32,
    align_right: bool,
}

/// Number of buttons that fit on the vertical main axis.
fn flex_rows(height: f32, button: f32, spacing: f32) -> usize {
    (((height + spacing) / (button + spacing)).floor() as usize).max(1)
}

/// Cross-axis columns needed for `count` buttons when wrapping column-first.
fn flex_columns(count: usize, rows: usize) -> usize {
    if count == 0 {
        1
    } else {
        count.div_ceil(rows.max(1)).max(1)
    }
}

fn flex_rail_width(columns: usize, button: f32, spacing: f32) -> f32 {
    let columns = columns.max(1) as f32;
    columns * button + (columns - 1.) * spacing
}

fn sidebar_trigger_rect(viewport: Rect) -> Rect {
    Rect::from_min_size(
        viewport.min,
        Vec2::new(
            f32::from(SIDEBAR_TRIGGER).min(viewport.width()),
            viewport.height(),
        ),
    )
}

fn sidebar_hover_target(viewport: Rect, visible: Rect, pointer: Option<Pos2>) -> bool {
    pointer.is_some_and(|p| {
        let trigger = sidebar_trigger_rect(viewport);
        viewport.contains(p) && (p.x < trigger.right() || visible.contains(p))
    })
}

fn chat_margin(inset: i8) -> egui::Margin {
    egui::Margin {
        left: inset + SIDEBAR_TRIGGER,
        ..egui::Margin::same(inset)
    }
}

/// Keeps one chip narrow enough that several files fit before the horizontal
/// scroll takes over. The full name remains available as hover text.
fn chip_name(name: &str) -> String {
    const MAX_CHARS: usize = 28;
    let mut chars = name.chars();
    let prefix: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resize_window(ui: &egui::Ui, bounds: Rect) {
    use egui::{CursorIcon, ResizeDirection as Edge};
    const GRIP: f32 = 5.;
    let ctx = ui.ctx();
    let Some((position, pressed)) = ctx.input(|i| {
        if i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false) {
            return None;
        }
        i.pointer
            .hover_pos()
            .map(|position| (position, i.pointer.primary_pressed()))
    }) else {
        return;
    };
    if !bounds.contains(position) {
        return;
    }
    let x = if position.x - bounds.left() < GRIP {
        -1
    } else if bounds.right() - position.x < GRIP {
        1
    } else {
        0
    };
    let y = if position.y - bounds.top() < GRIP {
        -1
    } else if bounds.bottom() - position.y < GRIP {
        1
    } else {
        0
    };
    let (direction, cursor) = match (x, y) {
        (-1, -1) => (Edge::NorthWest, CursorIcon::ResizeNwSe),
        (1, -1) => (Edge::NorthEast, CursorIcon::ResizeNeSw),
        (-1, 1) => (Edge::SouthWest, CursorIcon::ResizeNeSw),
        (1, 1) => (Edge::SouthEast, CursorIcon::ResizeNwSe),
        (-1, _) => (Edge::West, CursorIcon::ResizeHorizontal),
        (1, _) => (Edge::East, CursorIcon::ResizeHorizontal),
        (_, -1) => (Edge::North, CursorIcon::ResizeVertical),
        (_, 1) => (Edge::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
    }
}

fn paint_focus_glow(painter: &egui::Painter, rect: Rect, depth: f32, color: Color32) {
    let depth = depth.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let band = |near: [Pos2; 2], far: [Pos2; 2]| {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(near[0], color);
        mesh.colored_vertex(far[0], Color32::TRANSPARENT);
        mesh.colored_vertex(far[1], Color32::TRANSPARENT);
        mesh.colored_vertex(near[1], color);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    };
    let h = Vec2::new(depth, 0.);
    let v = Vec2::new(0., depth);
    band(
        [rect.left_top(), rect.left_bottom()],
        [rect.left_top() + h, rect.left_bottom() + h],
    );
    band(
        [rect.right_top(), rect.right_bottom()],
        [rect.right_top() - h, rect.right_bottom() - h],
    );
    band(
        [rect.left_top(), rect.right_top()],
        [rect.left_top() + v, rect.right_top() + v],
    );
    band(
        [rect.left_bottom(), rect.right_bottom()],
        [rect.left_bottom() - v, rect.right_bottom() - v],
    );
}

fn paint_edge_gradient(painter: &egui::Painter, edge: Rect, near: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(edge.left_top(), near);
    mesh.colored_vertex(edge.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(edge.right_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(edge.left_bottom(), near);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
const ARCHIVE_DISTANCE: f32 = 36.;
const ARCHIVE_EXIT: f32 = 220.;

/// What a right-drag archive gesture removes from the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ArchiveTarget {
    /// Chat or workspace-session rows. Multi-select only applies to Chat rows.
    Sessions(Vec<usize>),
    /// A named workspace header; archiving hides the container and all its rows.
    Workspace(usize),
    /// A structural node and every session below it. Its child rows follow the
    /// same slide/fade animation as the node row.
    Node { workspace: usize, node: u64 },
}

struct ArchiveSwipe {
    target: ArchiveTarget,
    start: Pos2,
    offset: f32,
    release: Option<(f64, bool)>,
}

impl ArchiveSwipe {
    fn affects_session(&self, index: usize) -> bool {
        matches!(&self.target, ArchiveTarget::Sessions(rows) if rows.contains(&index))
    }

    fn affects_workspace(&self, index: usize) -> bool {
        matches!(&self.target, ArchiveTarget::Workspace(workspace) if *workspace == index)
    }

    fn affects_node(&self, workspace: usize, node: u64) -> bool {
        matches!(
            &self.target,
            ArchiveTarget::Node {
                workspace: owner,
                node: id,
            } if *owner == workspace && *id == node
        )
    }

    fn update_offset(&mut self, position: Pos2, scale: f32) {
        self.offset = ((position.x - self.start.x) / scale).clamp(0., ARCHIVE_EXIT);
    }

    fn finish(&mut self, time: f64, released: bool) {
        self.release = Some((time, released && self.offset >= ARCHIVE_DISTANCE));
    }

    fn motion(&self, now: f64) -> (f32, f32, bool) {
        let (offset, finished) = if let Some((start, archive)) = self.release {
            let t = ((now - start) as f32 / 0.19).clamp(0., 1.);
            let eased = 1. - (1. - t).powi(3);
            let target = if archive { ARCHIVE_EXIT } else { 0. };
            (self.offset + (target - self.offset) * eased, t == 1.)
        } else {
            (self.offset, false)
        };
        (offset, (1. - offset / ARCHIVE_EXIT).clamp(0., 1.), finished)
    }
}

/// Right-edge archive affordances shared by every swipeable sidebar row.
/// Returns `(handle, archive)` icon rectangles.
fn archive_slots(art: &Art<'_>, row: Rect) -> (Rect, Rect) {
    let icon_size = Vec2::splat(24. * art.scale);
    let archive = Rect::from_center_size(
        Pos2::new(row.right() - 17. * art.scale, row.center().y),
        icon_size,
    );
    let handle = Rect::from_center_size(
        Pos2::new(row.right() - 41. * art.scale, row.center().y),
        icon_size,
    );
    (handle, archive)
}

/// Detects a primary press inside `row` that has moved right far enough to
/// start an archive gesture. `can_start` prevents a second swipe while one is
/// already animating.
fn archive_drag_start(ui: &egui::Ui, row: Rect, can_start: bool) -> Option<Pos2> {
    if !can_start {
        return None;
    }
    let (origin, position, down) = ui.ctx().input(|input| {
        (
            input.pointer.press_origin(),
            input.pointer.interact_pos(),
            input.pointer.primary_down(),
        )
    });
    let (origin, position) = (origin?, position?);
    let delta = position - origin;
    (down && delta.x > 0. && delta.x >= delta.y.abs() && row.contains(origin)).then_some(origin)
}

/// Painter for a row during an archive swipe: extend the horizontal clip over
/// the conversation area and fade the row as it leaves the sidebar.
fn archive_row_painter(
    ui: &egui::Ui,
    row: Rect,
    offset: f32,
    opacity: f32,
    scale: f32,
) -> egui::Painter {
    let mut painter = ui.painter().with_clip_rect(row);
    if offset > 0. {
        let viewport = ui.ctx().viewport_rect();
        let viewport = ui
            .ctx()
            .layer_transform_from_global(ui.layer_id())
            .map_or(viewport, |transform| transform * viewport);
        let clip = painter.clip_rect();
        painter.set_clip_rect(Rect::from_min_max(
            clip.min,
            Pos2::new(
                row.translate(Vec2::new(offset * scale, 0.))
                    .right()
                    .min(viewport.right()),
                clip.bottom(),
            ),
        ));
    }
    painter.multiply_opacity(opacity);
    painter
}

enum ShareScope {
    Pair,
    Session,
}

#[derive(Clone, Copy)]
enum ShareAction {
    Text,
    Markdown,
    Image,
}

#[derive(Clone, Copy)]
enum ImageKind {
    Pair,
    Screenshot,
}

struct ImageJob {
    kind: ImageKind,
    result: mpsc::Receiver<io::Result<image_output::Artifact>>,
}

enum Notice {
    Text(Cow<'static, str>),
    Error(Cow<'static, str>),
    SavedImage(ImageKind, image_output::Artifact),
}

impl From<&'static str> for Notice {
    fn from(text: &'static str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Notice {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

struct Harness {
    #[cfg(not(target_arch = "wasm32"))]
    fonts: egui::FontDefinitions,
    #[cfg(not(target_arch = "wasm32"))]
    window_controls: window_controls::WindowControls,
    sidebar_pinned: bool,
    sidebar_hovered: bool,
    sidebar_motion: SidebarMotion,
    #[cfg(target_arch = "wasm32")]
    web_sidebar_dismissed: bool,
    archive_swipe: Option<ArchiveSwipe>,
    textures: HashMap<&'static str, egui::TextureHandle>,
    terminals: HashMap<u64, terminal::Session>,
    /// Per-terminal-tab connection draft. Keeping it here (rather than in the
    /// live session) lets the tab menu reopen with the last URL even after a
    /// reconnect drops the old backend.
    terminal_drafts: HashMap<u64, terminal::Draft>,
    terminal_settings: Option<u64>,
    /// Active terminal bodies from the previous frame, used by the raw-input
    /// hook to claim a content-area right-click before egui_xterm sees it.
    terminal_pane_rects: Vec<(u64, Rect)>,
    /// Anchor of the terminal content-area menu. It lives across frames while
    /// the popup is open; the terminal view clears it when the popup closes or
    /// a row is chosen.
    terminal_context_click: Option<(u64, Pos2)>,
    /// True on the frame the right-click was claimed, so the popup is force-opened
    /// exactly once; later frames rely on egui's own open memory.
    terminal_menu_fresh: bool,
    theme_kind: theme::ThemeKind,
    workspace_open: bool,
    chats_open: bool,
    selected: usize,
    selected_chats: Vec<usize>,
    book: Book,
    store: Box<dyn SessionStore>,
    conversations: Vec<Conversation>,
    controls: SessionControls,
    muted: bool,
    /// Microphone/transcription state machine. Recording and transcription both
    /// run off the UI thread; `poll_voice` advances this once per frame.
    voice: VoiceInput,
    panes: PaneTree,
    /// UI-side queue for the `harness_pane` model tool. Requests arrive from
    /// the rig worker and are executed on this thread before the dock draws.
    pane_control: pane_control::Control,
    pane_bounds: Rect,
    /// True from the press on a dock separator until the primary button is
    /// released. Formula overlays and background math work are suspended for
    /// the whole gesture: a separator drag is not a text selection and must
    /// not re-lay out or re-upload formulas.
    pane_resizing: bool,
    search: String,
    draft: String,
    draft_focused: bool,
    chat_sort: Sort,
    workspace_sort: Sort,
    bookmark_filter: bool,
    status: Notice,
    image_job: Option<ImageJob>,
    toasts: egui_notify::Toasts,
    toast_textures: icons::ToastTextures,
    /// The saved-image link is an action, not a notification; it stays in the
    /// composer until dismissed so the directory can still be opened.
    saved_image: Option<(ImageKind, image_output::Artifact)>,
    md_cache: CommonMarkCache,
    mermaid: mermaid::MermaidCache,
    favicons: reply_meta::FaviconCache,
    math: std::rc::Rc<math::MathCache>,
    code: std::rc::Rc<code_block::CodeHighlighter>,
    markdown_docs: HashMap<PathBuf, Result<String, String>>,
    /// Open text/code editor tabs, keyed by absolute path. A read error is
    /// cached here too so the tab can explain why it is unavailable.
    editor_docs: HashMap<PathBuf, Result<editor::EditorDoc, String>>,
    /// Unsaved Rhai buffers keyed by provider category and ID. Saved text is in Book.
    script_docs: HashMap<adapter_editor::AdapterScript, editor::EditorDoc>,
    /// Open prompt buffers, keyed by registry ID rather than by dock location.
    prompt_docs: HashMap<prompts::Prompt, editor::EditorDoc>,
    /// One-shot keyboard focus after the dock has activated a requested prompt tab.
    focus_prompt_editor: Option<prompts::Prompt>,
    /// Pending metadata write for a dock change made during a pointer drag.
    layout_dirty: Option<f64>,
    /// A view requested from settings or inside a pane; the dock is
    /// borrowed out while panes draw, so the split runs after `put_dock`.
    pending_view: Option<PaneContent>,
    /// Tabs whose close was requested during this draw. Cleanup runs after the
    /// dock is put back so the "last tab showing this view" check sees the
    /// final tree, matching `harness_pane` close semantics. Populated only on
    /// actual close events; no per-frame layout diff is needed.
    pending_dock_closes: Vec<(u64, PaneContent)>,
    keymap: keymap::Keymap,
    focus_composer: bool,
    /// A secondary click captured at frame start. The tree widget consumes pointer
    /// clicks over a node, so the row menu remembers the click before rendering.
    tree_context_click: Option<Pos2>,
    math_warmup: MathWarmup,
    /// Thread whose formulas were already queued at the selected-session
    /// priority, so switching back does not re-parse the same page every frame.
    warmed_thread: Option<u64>,
}

/// Background warm-up for formula textures.
///
/// The latest page of every session is measured and then read one page at a
/// time, longest session first. Reading happens on the UI thread but in small
/// steps; layout and rasterization are time-sliced by `MathCache::pump`. Only
/// the page that appears on opening is warmed: older history stays lazy and is
/// rendered on demand, so startup never pays for a whole transcript.
#[derive(Default)]
struct MathWarmup {
    enabled: bool,
    phase: WarmupPhase,
    next_at: f64,
    measure: Vec<(usize, u64)>,
    lengths: Vec<(usize, u64)>,
    render: Vec<(usize, u64)>,
    cursor: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WarmupPhase {
    #[default]
    Idle,
    Measure,
    Render,
    Done,
}

/// Body text size for a UI font multiplier. Answers and Markdown panes wrap
/// their content in `roomy_style`, so body math is laid out at this size;
/// warming must use the same value or cache keys never match the formulas.
fn answer_body_size(font_scale: f32) -> f32 {
    theme::Typography::default().body * font_scale
}

impl MathWarmup {
    fn new(book: &sessions::Book) -> Self {
        let measure = book
            .sessions
            .iter()
            .enumerate()
            .filter(|(index, _)| book.is_visible(*index))
            .map(|(index, session)| (index, session.thread().id))
            .collect();
        Self {
            enabled: !cfg!(test),
            phase: WarmupPhase::Measure,
            next_at: 1.0,
            measure,
            lengths: Vec::new(),
            render: Vec::new(),
            cursor: 0,
        }
    }
}

/// One frame's outcome of the terminal connection dialog. The draft is edited
/// in place in `Harness::terminal_drafts`, so closing the dialog without
/// applying still preserves the URL and protocol for the next open.
enum TerminalSettingsAction {
    KeepOpen,
    Apply,
    Close,
    Invalid(terminal::GatewayError),
}

impl Harness {
    #[cfg(test)]
    fn new(ctx: &egui::Context) -> Self {
        Self::with_store(
            ctx,
            Ok(session_store::memory()),
            config_file::ConfigIo::memory(),
        )
    }

    /// Multiplier for all UI text. It comes from the persisted font size, not
    /// from the window layout scale.
    fn font_scale(&self) -> f32 {
        theme::ui_font_scale(self.book.font_size)
    }

    fn open(ctx: &egui::Context) -> Self {
        Self::with_store(
            ctx,
            session_store::open(),
            config_file::ConfigIo::platform(),
        )
    }

    fn with_store(
        ctx: &egui::Context,
        storage: Result<Box<dyn SessionStore>, String>,
        config_io: config_file::ConfigIo,
    ) -> Self {
        let (book, store, status, demo, config) = session_ui::restore(storage, config_io);
        let mut controls = SessionControls::for_book(&book);
        controls.config = config;
        let selected = book.starting_session(3);
        let selected_chats = if book.sessions[selected].is_chat() {
            vec![selected]
        } else {
            Vec::new()
        };
        let conversations = book
            .sessions
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let mut view = Conversation::default();
                if demo {
                    if let Some(status) = DEMO_CHAT_TASKS.get(index) {
                        view.task_status = *status;
                    } else if index == CHAT_NAMES.len() {
                        view.llm_connection = Some(LlmConnection::Disconnected);
                    }
                }
                view
            })
            .collect();
        let fonts = font_definitions();
        #[cfg(not(target_arch = "wasm32"))]
        ctx.set_fonts(fonts.clone());
        #[cfg(target_arch = "wasm32")]
        ctx.set_fonts(fonts);
        let theme_kind = book.theme;
        // The custom painter already uses the active palette. Register the same
        // visuals for egui's light/dark slots so default widgets inherit that
        // palette instead of the OS fallback.
        let visuals = theme::app_visuals_for(theme_kind);
        ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
        ctx.set_visuals_of(egui::Theme::Dark, visuals);
        ctx.set_theme(if theme_kind.dark() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        theme::apply_ui_font_size(ctx, book.font_size);
        let keymap = keymap::Keymap::from_records(&book.keybindings);
        let math_warmup = MathWarmup::new(&book);
        // Toasts keep a fixed shadow for their lifetime, so take the color from
        // the theme that is active when the app opens.
        let toast_shadow = egui::epaint::Shadow {
            offset: [4, 4],
            blur: 0,
            spread: 0,
            color: theme_kind.palette().shadow,
        };
        let mut harness = Self {
            #[cfg(not(target_arch = "wasm32"))]
            fonts,
            #[cfg(not(target_arch = "wasm32"))]
            window_controls: window_controls::WindowControls::default(),
            sidebar_pinned: false,
            sidebar_hovered: false,
            sidebar_motion: SidebarMotion::default(),
            #[cfg(target_arch = "wasm32")]
            web_sidebar_dismissed: false,
            archive_swipe: None,
            textures: HashMap::new(),
            terminals: HashMap::new(),
            terminal_drafts: HashMap::new(),
            terminal_settings: None,
            terminal_pane_rects: Vec::new(),
            terminal_context_click: None,
            terminal_menu_fresh: false,
            theme_kind,
            workspace_open: true,
            chats_open: true,
            selected,
            selected_chats,
            book,
            store,
            conversations,
            controls,
            muted: true,
            voice: VoiceInput::Idle,
            panes: PaneTree::conversation(),
            pane_control: pane_control::Control::new({
                let ctx = ctx.clone();
                move || ctx.request_repaint()
            }),
            pane_bounds: Rect::NOTHING,
            pane_resizing: false,
            search: String::new(),
            draft: String::new(),
            draft_focused: false,
            chat_sort: Sort::Time,
            workspace_sort: Sort::Time,
            bookmark_filter: false,
            status,
            image_job: None,
            toasts: egui_notify::Toasts::new()
                .with_anchor(egui_notify::Anchor::BottomRight)
                .with_margin(Vec2::new(18., 18.))
                .with_spacing(8.)
                .with_padding(Vec2::new(12., 9.))
                .with_max_width(460.)
                // Same hard offset block the app uses for its own floating cards.
                .with_shadow(toast_shadow),
            toast_textures: icons::ToastTextures::new(ctx),
            saved_image: None,
            md_cache: CommonMarkCache::default(),
            mermaid: mermaid::MermaidCache::default(),
            favicons: reply_meta::FaviconCache::default(),
            math: std::rc::Rc::new(math::MathCache::default()),
            code: std::rc::Rc::new(code_block::CodeHighlighter::new()),
            markdown_docs: HashMap::new(),
            editor_docs: HashMap::new(),
            script_docs: HashMap::new(),
            prompt_docs: HashMap::new(),
            focus_prompt_editor: None,
            layout_dirty: None,
            pending_view: None,
            pending_dock_closes: Vec::new(),
            keymap,
            focus_composer: false,
            tree_context_click: None,
            math_warmup,
            warmed_thread: None,
        };
        // Restore the last session's saved dock before the first frame so a
        // restart shows the same panes instead of a lone conversation pane.
        harness.load_layout_for(harness.selected);
        harness
    }

    /// Turns queued status text into bottom-right toasts. Text notifications are
    /// transient; a saved image becomes the composer's link instead.
    fn flush_status(&mut self, ctx: &egui::Context) {
        let notice = std::mem::replace(&mut self.status, Notice::Text(Cow::Borrowed("")));
        match notice {
            Notice::Text(text) if !text.is_empty() => {
                let toast = self.toasts.info(text.into_owned());
                toast
                    .closable(true)
                    .duration(std::time::Duration::from_secs(5));
                ctx.request_repaint();
            }
            Notice::Error(text) if !text.is_empty() => {
                let toast = self.toasts.error(text.into_owned());
                toast
                    .closable(true)
                    .duration(std::time::Duration::from_secs(8));
                ctx.request_repaint();
            }
            Notice::SavedImage(kind, artifact) => {
                self.saved_image = Some((kind, artifact));
            }
            Notice::Text(_) | Notice::Error(_) => {}
        }
    }

    fn handle_shortcuts(&mut self, actions: Vec<Shortcut>, ctx: &egui::Context) {
        let lang = self.book.language;
        let acted = !actions.is_empty();
        for action in actions {
            match action {
                Shortcut::ToggleSidebar => {
                    self.sidebar_pinned = !self.sidebar_pinned;
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.web_sidebar_dismissed = !self.sidebar_pinned;
                    }
                }
                Shortcut::OpenMore => self.controls.show_more = true,
                Shortcut::NewSession => {
                    let session = &self.book.sessions[self.selected];
                    let (workspace, node) = (session.workspace, session.node);
                    match node {
                        Some(node) => self.open_new_session_in_node(workspace, node),
                        None => self.open_new_session(workspace),
                    }
                }
                Shortcut::NewWorkspace => self.open_new_workspace(),
                Shortcut::ClosePane => {
                    if let Some(id) = self.panes.focused_id() {
                        let _ = self.close_pane_tab(id);
                    }
                }
                Shortcut::SplitRight => self.open_pick_view(Direction::Right),
                Shortcut::SplitDown => self.open_pick_view(Direction::Down),
                Shortcut::OpenTerminal => self.request_view(PaneContent::Terminal),
                Shortcut::OpenFiles => self.request_view(PaneContent::Files),
                Shortcut::OpenDiff => self.request_view(PaneContent::Diff),
                Shortcut::OpenUsage => self.request_view(PaneContent::Usage),
                Shortcut::FocusComposer => self.focus_composer = true,
                Shortcut::Help => self.controls.open_shortcuts(),
            }
        }
        if self.keymap.take_changed() {
            self.book.keybindings = self.keymap.records();
            self.persist_sessions();
            let conflicts = self.keymap.conflicts();
            if !conflicts.is_empty() {
                self.status = i18n::t(lang, Key::ShortcutConflict).into();
            }
            ctx.request_repaint();
        } else if acted {
            ctx.request_repaint();
        }
    }

    fn request_view(&mut self, content: PaneContent) {
        // Git views belong to repository nodes. Chat, direct workspace sessions
        // and plain nodes must not create a Diff pane from shortcuts or menus.
        if matches!(content, PaneContent::Diff) && !self.book.is_repo_session(self.selected) {
            self.status = i18n::t(self.book.language, Key::DiffRepoOnly).into();
            return;
        }
        // A requested pane lives behind the dock. Opening it from 「更多」
        // (adapter/prompt editors, guides) must leave the settings screen, otherwise
        // the tab is created but remains hidden until the user goes back.
        self.controls.show_more = false;
        self.pending_view = Some(content);
    }

    fn advance_archive(&mut self, ctx: &egui::Context, scale: f32) {
        let Some(swipe) = &mut self.archive_swipe else {
            return;
        };
        let (now, pointer, down, released, released_pos, cancelled) = ctx.input(|i| {
            let released_pos = i.events.iter().find_map(|event| match event {
                egui::Event::PointerButton {
                    pos,
                    pressed: false,
                    button,
                    ..
                } if *button == egui::PointerButton::Primary => Some(*pos),
                _ => None,
            });
            let cancelled = !i.focused
                || i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Touch {
                            phase: egui::TouchPhase::Cancel,
                            ..
                        }
                    )
                });
            (
                i.time,
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.button_released(egui::PointerButton::Primary),
                released_pos,
                cancelled,
            )
        });
        if swipe.release.is_none() {
            if let Some(pointer) = pointer.or(released_pos).or_else(|| {
                ctx.input(|input| input.pointer.hover_pos().or(input.pointer.latest_pos()))
            }) {
                swipe.update_offset(pointer, scale);
            }
            if !down || cancelled {
                swipe.finish(now, released && !cancelled);
            }
        }
        if swipe.motion(now).2 {
            let target = swipe
                .release
                .is_some_and(|(_, archive)| archive)
                .then(|| swipe.target.clone());
            self.archive_swipe = None;
            if let Some(target) = target {
                self.complete_archive(&target);
            }
        } else if swipe.release.is_some() {
            ctx.request_repaint();
        }
    }

    fn choose_chat(&mut self, row: usize, additive: bool) {
        if additive {
            if let Some(index) = self.selected_chats.iter().position(|&item| item == row) {
                self.selected_chats.remove(index);
            } else {
                self.selected_chats.push(row);
                self.selected_chats.sort_unstable();
            }
            return;
        }
        self.select_session(row);
        self.selected_chats.clear();
        if self.book.sessions[row].is_chat() {
            self.selected_chats.push(row);
        }
    }

    fn complete_archive(&mut self, target: &ArchiveTarget) {
        let lang = self.book.language;
        match target {
            ArchiveTarget::Sessions(rows) => {
                for &row in rows {
                    self.book.sessions[row].archived = true;
                }
                self.selected_chats.retain(|&row| self.book.is_visible(row));
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self
                        .selected_chats
                        .first()
                        .copied()
                        .or_else(|| self.first_visible_session())
                {
                    self.choose_chat(next, false);
                }
                self.status = i18n::archived_sessions(lang, rows.len()).into();
            }
            ArchiveTarget::Workspace(workspace) => {
                self.book.workspaces[*workspace].archived = true;
                // The selected session may live in the workspace that just
                // disappeared; move to the first still-visible session.
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self.first_visible_session()
                {
                    self.selected_chats.clear();
                    self.choose_chat(next, false);
                }
                self.status = i18n::t(lang, i18n::Key::ArchiveWorkspaceDone).into();
            }
            ArchiveTarget::Node { workspace, node } => {
                if self.book.node(*workspace, Some(*node)).is_none() {
                    return;
                }
                self.book.archive_node(*node);
                self.selected_chats.retain(|&row| self.book.is_visible(row));
                if !self.book.is_visible(self.selected)
                    && let Some(next) = self
                        .selected_chats
                        .first()
                        .copied()
                        .or_else(|| self.first_visible_session())
                {
                    self.choose_chat(next, false);
                }
                self.status = i18n::t(lang, i18n::Key::ArchiveNodeDone).into();
            }
        }
        self.persist_sessions();
    }

    fn first_visible_session(&self) -> Option<usize> {
        self.book
            .sessions
            .iter()
            .enumerate()
            .find_map(|(index, _)| self.book.is_visible(index).then_some(index))
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        egui::Panel::bottom("profile")
            .exact_size(art.profile_footer_height())
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 0)))
            .show(ui, |ui| self.sidebar_footer(ui, art));
        ui.add_space(48. * art.scale);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(art.widget_icon("search"));
                    egui::Frame::NONE
                        .fill(art.colors.paper)
                        .stroke(egui::Stroke::new(2. * art.scale, art.colors.ink))
                        .corner_radius(0)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let filter =
                                        art.flow_button(ui, "filter", "filter", 24., "筛选对话");
                                    show_menu(&filter, art.scale, |ui| {
                                        ui.checkbox(&mut self.bookmark_filter, "仅显示书签")
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    });
                                    let search = ui.add(
                                        egui::TextEdit::singleline(&mut self.search)
                                            .desired_width(f32::INFINITY)
                                            .frame(egui::Frame::NONE)
                                            .margin(egui::Margin::ZERO)
                                            .font(FontId::proportional(18. * art.font_scale))
                                            .text_color(art.colors.ink)
                                            .hint_text(
                                                egui::RichText::new("Search")
                                                    .color(art.colors.muted),
                                            ),
                                    );
                                    let search = search.accessible_name(crate::i18n::t(
                                        self.book.language,
                                        Key::A11ySearch,
                                    ));
                                    clipboard::edit_menu(&search, art.scale);
                                },
                            );
                        });
                });
            });
        ui.add_space(6. * art.scale);
        egui::ScrollArea::vertical()
            .id_salt("sidebar-list")
            .auto_shrink([false; 2])
            .show(ui, |ui| self.sidebar_list(ui, art));
    }

    fn sidebar_list(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let ctx = ui.ctx().clone();
        let c = art.colors;
        let query = self.search.to_lowercase();
        if sidebar_header(
            ui,
            art,
            "Workspace",
            &mut self.workspace_open,
            Some((&mut self.workspace_sort, "最新消息时间")),
            HeaderCreate {
                session: "创建命名工作区",
                node: None,
                level: 0,
            },
            None,
        )
        .create
        {
            self.open_new_workspace();
        }
        if self.workspace_open {
            self.named_workspace_sections(ui, art, &query);
        }
        if sidebar_header(
            ui,
            art,
            "Chat",
            &mut self.chats_open,
            Some((&mut self.chat_sort, "时间")),
            HeaderCreate {
                session: "创建 Chat 会话",
                node: None,
                level: 0,
            },
            None,
        )
        .create
        {
            self.open_new_session(CHAT_CONTAINER);
        }
        if self.chats_open {
            let order = match self.chat_sort {
                Sort::Time => [0, 1, 2, 3],
                Sort::Status => [1, 0, 2, 3],
                Sort::Language => [3, 0, 1, 2],
            };
            for i in order
                .into_iter()
                .chain(CHAT_NAMES.len()..self.book.sessions.len())
            {
                let Some(session) = self.book.sessions.get(i) else {
                    continue;
                };
                if !session.is_chat()
                    || session.archived
                    || !session.title.to_lowercase().contains(&query)
                    || (self.bookmark_filter && !session.thread().has_bookmarks())
                {
                    continue;
                }
                let row_height = art.sidebar_row_height(33.);
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_height),
                    Sense::hover(),
                );
                let frame = art.sidebar_row_frame(row);
                let icon_size = Vec2::splat(24. * art.scale);
                let (handle_rect, archive_rect) = archive_slots(art, row);
                let selected = self.selected_chats.contains(&i);
                let active = self.selected == i;
                let hovered = ctx.pointer_hover_pos().is_some() && ui.rect_contains_pointer(row);
                let status_tip = session_status::tooltip(
                    self.conversations[i].task_status,
                    self.conversations[i].llm_connection,
                );
                let response = ui
                    .interact(
                        frame,
                        ui.scope_id().with(("chat", i)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::tree_item(
                    &response,
                    &session.title,
                    selected || active,
                    1,
                    None,
                    None,
                );
                crate::a11y::describe(&response, &status_tip);
                let press_delta = ctx.input(|input| {
                    input
                        .pointer
                        .press_origin()
                        .zip(input.pointer.interact_pos())
                        .filter(|_| input.pointer.primary_down())
                        .map(|(origin, position)| position - origin)
                });
                if let Some(start) = archive_drag_start(ui, row, self.archive_swipe.is_none()) {
                    let rows = if self.selected_chats.contains(&i) && self.selected_chats.len() > 1
                    {
                        self.selected_chats.clone()
                    } else {
                        vec![i]
                    };
                    self.archive_swipe = Some(ArchiveSwipe {
                        target: ArchiveTarget::Sessions(rows),
                        start,
                        offset: 0.,
                        release: None,
                    });
                }
                let swipe = self
                    .archive_swipe
                    .as_ref()
                    .filter(|swipe| swipe.affects_session(i));
                let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
                    let (offset, opacity, _) = swipe.motion(ctx.input(|input| input.time));
                    (offset, opacity, true)
                });
                let show_archive = selected || hovered || swiping;
                if response.clicked() && !press_delta.is_some_and(|delta| delta.x >= 1.) {
                    self.choose_chat(
                        i,
                        ctx.input(|input| input.modifiers.ctrl || input.modifiers.command),
                    );
                }
                let conversation = &self.conversations[i];
                let response = response.on_hover_text(status_tip);
                let highlighted = hovered || response.has_focus();
                let shift = Vec2::new(offset * art.scale, 0.);
                let row_frame = frame.translate(shift);
                let row_painter = archive_row_painter(ui, row, offset, opacity, art.scale);
                if selected {
                    row_painter.rect_filled(row_frame, art.radius(5.), c.paper);
                }
                art.sidebar_row_feedback(
                    &row_painter,
                    &response,
                    row_frame,
                    highlighted,
                    selected || swiping,
                );
                if show_archive {
                    art.paint_icon(&row_painter, "chevrons-right", handle_rect.translate(shift));
                    art.paint_icon(&row_painter, "archive", archive_rect.translate(shift));
                }
                session_status::paint_task(
                    &row_painter,
                    art,
                    Rect::from_center_size(
                        row_frame.left_center()
                            + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
                        icon_size,
                    ),
                    conversation.task_status,
                );
                let mut title_clip = frame;
                title_clip.set_right(handle_rect.left());
                if let Some(connection) = conversation.llm_connection {
                    let connection_rect = Rect::from_center_size(
                        title_clip.right_center() - Vec2::new(14. * art.scale, 0.),
                        icon_size,
                    );
                    title_clip.set_right(connection_rect.left());
                    session_status::paint_connection(
                        &row_painter,
                        art,
                        connection_rect.translate(shift),
                        connection,
                    );
                }
                let time = ctx.input(|input| input.time);
                art.sidebar_row_title_marquee(
                    &row_painter.with_clip_rect(title_clip.translate(shift)),
                    ui.make_persistent_id(("chat-title", self.book.sessions[i].threads[0].id)),
                    row_frame,
                    &self.book.sessions[i].title,
                    hovered,
                    time,
                );
            }
        }
    }

    fn sidebar_footer(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        // The sidebar is clipped at its own right edge, while the 36-point name
        // stays at the configured UI font size when the window (and with it the
        // sidebar) shrinks. Lay the row out from the right so the profile
        // controls always keep their slots; the avatar and name share what is
        // left, and the name truncates instead of pushing the lock button out.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            self.profile_controls(ui, art);
            // Reserve the avatar width before the name is measured, so the
            // truncating label cannot steal the avatar's slot. The name child is
            // left-to-right, keeping the text adjacent to the avatar.
            let avatar = 46. * art.scale;
            let gap = ui.spacing().item_spacing.x;
            let name_width = (ui.available_width() - avatar - gap).max(0.);
            ui.allocate_ui_with_layout(
                Vec2::new(name_width, ui.max_rect().height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("User")
                                .size(36. * art.font_scale)
                                .color(art.colors.ink),
                        )
                        .truncate(),
                    );
                },
            );
            ui.add(art.widget_image("avatar", 46.));
        });
    }

    /// Profile controls in right-to-left order, because the footer lays them
    /// out from the sidebar's right edge: the lock sits rightmost, then the
    /// theme toggle, then "more".
    fn profile_controls(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let lock_tip = if self.sidebar_pinned {
            "取消固定侧边栏"
        } else {
            "固定侧边栏"
        };
        let lock = art.flow_button(
            ui,
            "lock",
            if self.sidebar_pinned {
                "unlock"
            } else {
                "unlock-alt"
            },
            24.,
            lock_tip,
        );
        crate::a11y::toggle(&lock, lock_tip, self.sidebar_pinned);
        if lock.clicked() {
            self.sidebar_pinned = !self.sidebar_pinned;
        }
        if art
            .flow_button(
                ui,
                "theme",
                if self.effective_dark() {
                    "sun-alt"
                } else {
                    "sun"
                },
                24.,
                "切换浅色 / 深色",
            )
            .clicked()
        {
            self.toggle_light_dark(ui.ctx(), art);
        }
        let more = art.flow_button(ui, "profile-more", "more-horizontal", 24., "更多");
        if more.clicked() {
            self.controls.show_more = true;
            ui.ctx().request_repaint();
        }
    }

    /// Claims a right-click inside a terminal body before egui updates pointer
    /// state, so `egui_xterm`'s built-in context menu never opens. The click is
    /// remembered for the pane that draws this frame and handled there.
    fn capture_terminal_context_click(&mut self, raw: &mut egui::RawInput) {
        if self.terminal_pane_rects.is_empty() {
            return;
        }
        let panes = self.terminal_pane_rects.clone();
        let mut captured = None;
        raw.events.retain(|event| {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                ..
            } = event
                && let Some((id, _)) = panes.iter().find(|(_, rect)| rect.contains(*pos))
            {
                captured = Some((*id, *pos));
                false
            } else {
                true
            }
        });
        if let Some(click) = captured {
            self.terminal_context_click = Some(click);
            self.terminal_menu_fresh = true;
        }
    }

    /// Per-pane terminal connection editor. The draft lives in
    /// `terminal_drafts` and is edited in place, so every keystroke survives
    /// closing or cancelling the dialog and reopening the content menu; only
    /// applying drops the live session and reconnects on the next frame.
    fn terminal_settings_modal(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        use TerminalSettingsAction as Action;

        let Some(id) = self.terminal_settings else {
            return;
        };
        let lang = self.book.language;
        let mut apply = false;
        let mut cancel = false;
        let action = {
            let draft = self.terminal_drafts.entry(id).or_default();
            #[cfg(target_arch = "wasm32")]
            {
                draft.remote = true;
            }
            let output = egui::Modal::new(egui::Id::unique(("terminal-settings", id))).show(
                ui.ctx(),
                |ui| {
                    roomy_style(ui.style_mut(), art.scale);
                    ui.heading(i18n::t(lang, Key::TerminalSettingsTitle));
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        ui.radio_value(
                            &mut draft.remote,
                            false,
                            i18n::t(lang, Key::TerminalSettingsLocal),
                        );
                        ui.radio_value(
                            &mut draft.remote,
                            true,
                            i18n::t(lang, Key::TerminalSettingsRemote),
                        );
                    }
                    #[cfg(target_arch = "wasm32")]
                    ui.label(i18n::t(lang, Key::TerminalSettingsWasmOnly));
                    if draft.remote || cfg!(target_arch = "wasm32") {
                        let url_label = ui.label(i18n::t(lang, Key::TerminalGatewayUrl));
                        let url = ui.add(
                            egui::TextEdit::singleline(&mut draft.url).hint_text("wss://host/pty"),
                        );
                        let url = url.labelled_by(url_label.id);
                        clipboard::edit_menu(&url, art.scale);
                        crate::widgets::labeled_input(
                            ui,
                            i18n::t(lang, Key::TerminalGatewayProtocol),
                            |ui, label_id| {
                                egui::ComboBox::from_id_salt("terminal-gateway-protocol")
                                    .selected_text(draft.protocol.label())
                                    .show_ui(ui, |ui| {
                                        for protocol in terminal::GatewayProtocol::ALL {
                                            ui.selectable_value(
                                                &mut draft.protocol,
                                                protocol,
                                                protocol.label(),
                                            );
                                        }
                                    })
                                    .response
                                    .labelled_by(label_id);
                            },
                        );
                        let token_label = ui.label(i18n::t(lang, Key::TerminalGatewayToken));
                        let token = ui.add(
                            egui::TextEdit::singleline(&mut draft.token)
                                .password(true)
                                .hint_text("token"),
                        );
                        let token = token.labelled_by(token_label.id);
                        clipboard::edit_menu(&token, art.scale);
                        ui.weak(i18n::t(lang, Key::TerminalGatewayTokenHint));
                        ui.label(i18n::t(lang, Key::TerminalGatewaySecurity));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(i18n::t(lang, Key::TerminalGatewayApply))
                            .clicked()
                        {
                            apply = true;
                        }
                        if ui
                            .button(i18n::t(lang, Key::TerminalGatewayCancel))
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                },
            );
            if apply {
                let remote = draft.remote || cfg!(target_arch = "wasm32");
                draft.remote = remote;
                if remote && let Err(error) = terminal::validate_gateway_url(&draft.url) {
                    // Leave the dialog open for correction; the edited value is
                    // already in the map, so the next open restores it.
                    Action::Invalid(error)
                } else {
                    Action::Apply
                }
            } else if cancel || output.should_close() {
                Action::Close
            } else {
                Action::KeepOpen
            }
        };
        match action {
            Action::Apply => {
                self.terminals.remove(&id);
                self.terminal_settings = None;
                ui.ctx().request_repaint();
            }
            Action::Close => self.terminal_settings = None,
            Action::Invalid(error) => self.status = error.text(lang).into(),
            Action::KeepOpen => {}
        }
    }

    fn conversation_index(&self) -> usize {
        self.selected
    }

    /// Latches a dock-separator gesture from its press frame. `resize_cursor`
    /// follows the current seam, which moves away from the press origin while
    /// dragging, so check only on the press and keep the latch until release.
    /// Formula overlays and background math work stay suppressed for the whole
    /// gesture; the separator is not a text selection.
    fn update_pane_resizing(&mut self, ctx: &egui::Context, scale: f32) {
        let (primary_down, separator_pressed) = ctx.input(|input| {
            (
                input.pointer.primary_down(),
                input.pointer.button_pressed(egui::PointerButton::Primary)
                    && input
                        .pointer
                        .press_origin()
                        .is_some_and(|origin| self.panes.resize_cursor(origin, scale).is_some()),
            )
        });
        if !primary_down {
            self.pane_resizing = false;
        } else if separator_pressed {
            self.pane_resizing = true;
        }
        self.math.set_selection_suppressed(self.pane_resizing);
    }

    /// Queues the target session's formulas ahead of the background warm-up.
    /// This runs before the transcript draws, so its visible formulas are
    /// already on the fast path when the first frame is painted.
    fn promote_visible_math(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        let thread = self.book.sessions[self.selected].thread().id;
        if self.warmed_thread == Some(thread) {
            return;
        }
        self.warmed_thread = Some(thread);
        if !self.conversations[self.selected].loaded {
            return;
        }
        let font_size = answer_body_size(art.font_scale);
        let ppp = ctx.pixels_per_point();
        let math = std::rc::Rc::clone(&self.math);
        let mermaid = &mut self.mermaid;
        for pair in &self.conversations[self.selected].pairs {
            for text in [&pair.question, &pair.answer] {
                math.prefetch_text(
                    text,
                    art.colors.ink,
                    ppp,
                    font_size,
                    math::MathPriority::Selected,
                );
                for source in markdown::mermaid_sources(text) {
                    mermaid.prefetch(ctx, art, &source);
                }
            }
        }
    }

    /// Warms one session step at a time while the app is idle. Measuring order
    /// decides which latest pages are read first; rendering order then favours
    /// the longest sessions.
    fn warm_math(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        if !self.math_warmup.enabled {
            return;
        }
        // Do not start new formula layout while the pointer is held; dock
        // separator drags must spend the UI thread on relayout, not warm-up.
        if ctx.input(|input| input.pointer.primary_down()) {
            return;
        }
        let now = ctx.input(|input| input.time);
        if now < self.math_warmup.next_at {
            return;
        }
        match self.math_warmup.phase {
            WarmupPhase::Measure => {
                let Some((_, thread)) = self.math_warmup.measure.pop() else {
                    self.math_warmup
                        .lengths
                        .sort_by_key(|item| std::cmp::Reverse(item.0));
                    self.math_warmup.render = std::mem::take(&mut self.math_warmup.lengths);
                    self.math_warmup.phase = WarmupPhase::Render;
                    return;
                };
                if let Ok(length) = self.store.len(thread) {
                    self.math_warmup.lengths.push((length, thread));
                }
                self.math_warmup.next_at = now + 0.05;
            }
            WarmupPhase::Render => {
                let Some((_, thread)) = self
                    .math_warmup
                    .render
                    .get(self.math_warmup.cursor)
                    .copied()
                else {
                    self.math_warmup.phase = WarmupPhase::Done;
                    return;
                };
                self.math_warmup.cursor += 1;
                if let Ok(end) = self.store.len(thread)
                    && let Ok(page) = self.store.page(thread, end, sessions::PAGE_SIZE)
                {
                    let font_size = answer_body_size(art.font_scale);
                    let ppp = ctx.pixels_per_point();
                    let math = std::rc::Rc::clone(&self.math);
                    let mermaid = &mut self.mermaid;
                    for pair in &page {
                        for text in [&pair.question, &pair.answer] {
                            math.prefetch_text(
                                text,
                                art.colors.ink,
                                ppp,
                                font_size,
                                math::MathPriority::Background,
                            );
                            for source in markdown::mermaid_sources(text) {
                                mermaid.prefetch(ctx, art, &source);
                            }
                        }
                    }
                }
                self.math_warmup.next_at = now + 0.05;
            }
            WarmupPhase::Idle | WarmupPhase::Done => {}
        }
    }

    fn effective_dark(&self) -> bool {
        self.theme_kind.dark()
    }

    fn palette(&self) -> Palette {
        self.theme_kind.palette()
    }

    fn chat(&mut self, ui: &mut egui::Ui, art: &Art<'_>, layout: WindowLayout) {
        let top = layout.top.max(HEADER);
        let chat = art.rect([layout.left, top, layout.chat_width(), layout.size.y - top]);
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("chat").max_rect(chat),
            |ui| {
                ui.shrink_clip_rect(chat);
                self.ensure_history();
                self.promote_visible_math(ui.ctx(), art);
                // The panel must reserve the full natural composer height; otherwise its
                // action row is laid out below the window and clipped.
                let queue_height = self.queue_height(art, chat.height());
                let queue_space = if queue_height > 0. {
                    queue_height + ui.spacing().item_spacing.y
                } else {
                    0.
                };
                let composer_height =
                    (self.composer_natural_height(ui, art) + queue_space).min(chat.height());
                let composer = egui::Panel::bottom("composer")
                    .frame(egui::Frame::NONE)
                    .exact_size(composer_height)
                    .show(ui, |ui| {
                        self.composer_with_queue(ui, art, chat.height(), queue_height)
                    });
                if (composer.response.rect.bottom() - chat.bottom()).abs() > 1. {
                    // A bottom panel anchors using its previous measured height.
                    ui.ctx().request_repaint();
                }
                let index = self.conversation_index();
                let thread = self.book.sessions[index].thread().id;
                // When the pane is shorter than the composer, the panel may claim the whole
                // chat rect. Clip the transcript to the area above it (zero height means no
                // room for messages), so text can never show through the transparent input
                // area as "half covered, half visible".
                let content = Rect::from_min_max(
                    chat.min,
                    Pos2::new(
                        chat.right(),
                        composer.response.rect.top().min(chat.bottom()),
                    ),
                );
                let pending = self
                    .controls
                    .pending
                    .get(&thread)
                    .map(session_ui::Pending::view);
                let action = if content.height() >= 24. * art.scale {
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt("conversation-area")
                            .max_rect(content),
                        |ui| {
                            ui.shrink_clip_rect(content);
                            ui.push_id(("conversation", thread), |ui| {
                                let mut caches = markdown::MarkdownCaches {
                                    markdown: &mut self.md_cache,
                                    mermaid: &mut self.mermaid,
                                    math: &self.math,
                                    code: &self.code,
                                    code_theme: self.book.code_theme,
                                    favicons: &mut self.favicons,
                                };
                                self.conversations[index].show(
                                    ui,
                                    art,
                                    self.image_job.is_none(),
                                    pending,
                                    &mut caches,
                                    self.book.language,
                                )
                            })
                            .inner
                        },
                    )
                    .inner
                } else {
                    None
                };
                match action {
                    Some((pair, PairAction::Share(action))) => {
                        self.share(ui.ctx(), action, Some(pair))
                    }
                    Some((pair, PairAction::Regenerate)) => {
                        if let Err(error) = self.regenerate(index, pair, ui.ctx()) {
                            self.status = Notice::Error(error.into());
                        }
                    }
                    Some((pair, PairAction::Edited)) => self.save_pair(index, pair),
                    Some((pair, PairAction::Remember)) => self.remember_pair(index, pair),
                    Some((_, PairAction::LoadEarlier)) => {
                        self.load_earlier(index);
                        ui.ctx().request_repaint();
                    }
                    Some((_, PairAction::StopPending)) => {
                        self.stop_pending(index, thread, ui.ctx())
                    }
                    Some((_, PairAction::OpenSource(url))) => {
                        if let Err(error) = reply_meta::open_url(&url) {
                            self.status = Notice::Error(error.into());
                        }
                    }
                    None => {}
                }
            },
        );
    }

    /// Height needed by the attachment chips row, the input row, both button rails
    /// and the reserved action row.
    fn composer_natural_height(&self, ui: &egui::Ui, art: &Art<'_>) -> f32 {
        const BUTTON: f32 = 24.;
        let spacing = ui.spacing().item_spacing;
        let button = BUTTON * art.scale;
        let tallest = self
            .composer_output_buttons()
            .len()
            .max(self.composer_input_buttons().len());
        let rail = tallest as f32 * button + tallest.saturating_sub(1) as f32 * spacing.y;
        let notice = (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
        let attachments = if self.composer_attachment_count() == 0 {
            0.
        } else {
            self.composer_attachment_row_height(ui, art) + spacing.y
        };
        2. * 6. * art.scale + attachments + rail + notice + spacing.y
    }

    /// One fixed row is enough for the chips because long selections scroll
    /// horizontally; wrapping into extra rows would make the composer height
    /// depend on file names and move the pane split while the user edits.
    fn composer_attachment_row_height(&self, ui: &egui::Ui, art: &Art<'_>) -> f32 {
        (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small) + 8. * art.scale)
    }

    #[cfg(test)]
    fn composer(&mut self, ui: &mut egui::Ui, art: &Art<'_>, max_height: f32) {
        let queue_height = self.queue_height(art, max_height);
        self.composer_with_queue(ui, art, max_height, queue_height);
    }

    fn composer_with_queue(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        max_height: f32,
        queue_height: f32,
    ) {
        const BUTTON: f32 = 24.;
        // Enter sends, Shift+Enter inserts a newline. Consume the plain-Enter key event
        // before the multiline TextEdit sees it so it does not also add a line break.
        let ctx = ui.ctx().clone();
        let mut send_after_edit = false;
        if self.draft_focused {
            let plain_enter = |event: &egui::Event| {
                matches!(event, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. }
                    if !modifiers.shift && !modifiers.ctrl && !modifiers.command && !modifiers.alt)
            };
            if ctx.input(|input| input.events.iter().any(plain_enter)) {
                ctx.input_mut(|input| {
                    input.events.retain(|event| {
                        !matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::Enter,
                                pressed: true,
                                ..
                            }
                        )
                    })
                });
                // Defer the send until the multiline edit has consumed every
                // text event from this frame. Sending here would take the draft
                // before characters typed in the same input batch are inserted,
                // leaving them behind in the composer. Enter is consumed even
                // when the draft still looks empty because those text events
                // are applied later in this frame.
                send_after_edit = true;
            }
        }
        egui::Frame::NONE
            .inner_margin(chat_margin(6))
            .show(ui, |ui| {
                let spacing = ui.spacing().item_spacing;
                if queue_height > 0. {
                    self.show_message_queue(ui, art, queue_height);
                }
                let queue_space = if queue_height > 0. {
                    queue_height + spacing.y
                } else {
                    0.
                };
                let button = BUTTON * art.scale;
                let natural_edit = 6. * button + 5. * spacing.y;
                let left = self.composer_output_buttons();
                let right = self.composer_input_buttons();
                // The taller rail defines the natural composer height at normal sizes.
                let tallest = left.len().max(right.len());
                let natural_rail =
                    tallest as f32 * button + tallest.saturating_sub(1) as f32 * spacing.y;
                // Keep one action row reserved even when empty: the saved-image link
                // must not move the composer or change the pane split.
                let notice_height =
                    (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
                let notice_gap = notice_height + spacing.y;
                let frame = 6. * art.scale;
                let attachment_height = if self.composer_attachment_count() == 0 {
                    0.
                } else {
                    self.composer_attachment_row_height(ui, art)
                };
                let attachment_gap = if attachment_height > 0. {
                    attachment_height + spacing.y
                } else {
                    0.
                };
                let row_available =
                    (max_height - queue_space - 2. * frame - notice_gap - attachment_gap)
                        .max(button);
                let row_height = row_available.min(natural_rail);
                let edit_height = natural_edit.min(row_height);
                if attachment_height > 0. {
                    self.composer_attachments(ui, art, attachment_height);
                }
                // Flexbox: vertical main axis, horizontal cross axis. When the row is
                // compressed the button columns wrap and take width from the input instead
                // of growing past the composer.
                let rows = flex_rows(row_height, button, spacing.y);
                let left_width = flex_rail_width(flex_columns(left.len(), rows), button, spacing.x);
                let right_width =
                    flex_rail_width(flex_columns(right.len(), rows), button, spacing.x);
                let edit_width =
                    (ui.available_width() - left_width - right_width - 2. * spacing.x).max(0.);
                ui.horizontal_top(|ui| {
                    self.composer_buttons(
                        ui,
                        art,
                        &left,
                        BUTTON,
                        ComposerRail {
                            height: row_height,
                            width: left_width,
                            align_right: false,
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(edit_width, edit_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("draft")
                                .max_height(edit_height)
                                .min_scrolled_height(edit_height)
                                .auto_shrink([false; 2])
                                .show(ui, |ui| {
                                    let draft = ui.add(self.draft_edit(art));
                                    let draft = draft.accessible_name(crate::i18n::t(
                                        self.book.language,
                                        Key::A11yComposer,
                                    ));
                                    self.draft_focused = draft.has_focus();
                                    if self.focus_composer {
                                        draft.request_focus();
                                        self.draft_focused = true;
                                        self.focus_composer = false;
                                    }
                                    clipboard::edit_menu(&draft, art.scale);
                                });
                        },
                    );
                    self.composer_buttons(
                        ui,
                        art,
                        &right,
                        BUTTON,
                        ComposerRail {
                            height: row_height,
                            width: right_width,
                            align_right: true,
                        },
                    );
                });
                if send_after_edit && self.composer_has_content() {
                    self.send_draft(&ctx);
                }
                if self.saved_image.is_some() {
                    self.saved_image_notice(ui, art);
                }
            });
    }

    /// The composer sends when there is text or at least one attachment; a
    /// file-only message uses a neutral prompt in `attachments`.
    fn composer_has_content(&self) -> bool {
        !self.draft.trim().is_empty() || self.composer_attachment_count() > 0
    }

    fn composer_attachment_count(&self) -> usize {
        self.draft_attachment_count()
    }

    /// Attachment chips above the input row. The row is horizontally scrollable
    /// instead of wrapping so its height stays constant and never resizes the
    /// pane split. Removal is applied after the draw to release the map borrow.
    fn composer_attachments(&mut self, ui: &mut egui::Ui, art: &Art<'_>, height: f32) {
        let thread = self.book.sessions[self.selected].thread().id;
        let lang = self.book.language;
        let Some(list) = self.controls.attachments.get(&thread) else {
            return;
        };
        let mut remove = None;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                egui::ScrollArea::horizontal()
                    .id_salt(("attachments", thread))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, attachment) in list.iter().enumerate() {
                                egui::Frame::NONE
                                    .fill(art.colors.sidebar)
                                    .stroke(egui::Stroke::new(1. * art.scale, art.colors.divider))
                                    .corner_radius(art.radius(9.))
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(chip_name(&attachment.name))
                                                    .font(egui::FontId::proportional(
                                                        theme::Typography::default().small
                                                            * art.font_scale,
                                                    ))
                                                    .color(art.colors.ink),
                                            )
                                            .on_hover_text(i18n::attachment_hover(
                                                lang,
                                                &attachment.name,
                                                attachment.bytes,
                                                attachment.truncated,
                                            ));
                                            let remove_clicked = ui
                                                .push_id(("attachment-chip", index), |ui| {
                                                    art.flow_button(
                                                        ui,
                                                        "remove",
                                                        "x",
                                                        16.,
                                                        i18n::t(lang, Key::AttachmentRemove),
                                                    )
                                                })
                                                .inner
                                                .clicked();
                                            if remove_clicked {
                                                remove = Some(index);
                                            }
                                        });
                                    });
                            }
                        });
                    });
            },
        );
        if let Some(index) = remove
            && let Some(list) = self.controls.attachments.get_mut(&thread)
        {
            list.remove(index);
            if list.is_empty() {
                self.controls.attachments.remove(&thread);
            }
        }
    }

    /// Opens the platform picker for the active thread. One picker at a time
    /// keeps repeated clicks from stacking desktop portals; the async browser
    /// path would otherwise overwrite the pending `onchange` handler.
    fn pick_attachments(&mut self, ctx: &egui::Context) {
        if self.controls.attach_pick.is_some() {
            return;
        }
        let thread = self.book.sessions[self.selected].thread().id;
        let title = i18n::t(self.book.language, Key::AttachmentPickerTitle);
        self.controls.attach_pick = Some((thread, attachments::pick(ctx.clone(), title)));
    }

    /// Polls the platform picker without blocking. `try_recv` is enough on the
    /// web too: the Blob read finishes inside `spawn_local` and requests a
    /// repaint. Results are stored under the thread that opened the picker.
    fn poll_attachment_pick(&mut self) {
        let Some((thread, receive)) = self.controls.attach_pick.take() else {
            return;
        };
        match receive.try_recv() {
            Ok(outcome) => self.apply_attachment_pick(thread, outcome),
            Err(mpsc::TryRecvError::Empty) => {
                self.controls.attach_pick = Some((thread, receive));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                let lang = self.book.language;
                self.status = Notice::Error(i18n::t(lang, Key::AttachmentPickFailed).into());
            }
        }
    }

    fn apply_attachment_pick(&mut self, thread: u64, outcome: attachments::PickOutcome) {
        let lang = self.book.language;
        let (mut errors, added) = match outcome {
            Ok(outcome) => (outcome.errors, outcome.attachments),
            Err(error) => {
                self.status = Notice::Error(i18n::attachment_error(lang, &error).into());
                return;
            }
        };
        let mut list = self
            .controls
            .attachments
            .remove(&thread)
            .unwrap_or_default();
        for attachment in added {
            if list.len() >= attachments::MAX_FILES {
                errors.push(crate::attachments::AttachmentError::TooMany {
                    max: attachments::MAX_FILES,
                });
                break;
            }
            if list
                .iter()
                .any(|item| item.name == attachment.name && item.bytes == attachment.bytes)
            {
                continue;
            }
            list.push(attachment);
        }
        if !list.is_empty() {
            self.controls.attachments.insert(thread, list);
        }
        if let Some(error) = errors.first() {
            self.status = Notice::Error(i18n::attachment_error(lang, error).into());
        }
    }

    /// The draft editor. `desired_rows(1)` keeps the empty intrinsic height below the
    /// scroll viewport so no scrollbar shows before the user types; the surrounding
    /// `ScrollArea::min_scrolled_height` still holds the box open at `edit_height`, and the
    /// text grows (and scrolls) once the draft is long.
    fn draft_edit(&mut self, art: &Art<'_>) -> egui::TextEdit<'_> {
        let thread = self.book.sessions[self.selected].thread().id;
        egui::TextEdit::multiline(&mut self.draft)
            .id_salt(("draft-text", thread))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(3, 2))
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .font(FontId::proportional(18. * art.font_scale))
            .hint_text(
                egui::RichText::new("Edit message")
                    .font(FontId::proportional(18. * art.font_scale))
                    .color(art.colors.muted),
            )
    }

    fn saved_image_notice(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let Some((kind, artifact)) = &self.saved_image else {
            return;
        };
        let kind = *kind;
        let height = (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
        let mut dismiss = false;
        let mut failure = None;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                if let Some(error) = image_link(ui, kind, artifact) {
                    failure = Some(error);
                }
                if art
                    .flow_button(
                        ui,
                        "dismiss-saved-image",
                        "x",
                        18.,
                        i18n::t(self.book.language, Key::DismissSavedImage),
                    )
                    .clicked()
                {
                    dismiss = true;
                }
            },
        );
        if let Some(error) = failure {
            self.status = error.into();
        }
        if dismiss {
            self.saved_image = None;
        }
    }

    fn composer_output_buttons(&self) -> [ComposerButton; 3] {
        [
            ComposerButton {
                id: "share-session",
                icon: "share",
                tip: "分享会话",
                action: ComposerAction::Share,
            },
            ComposerButton {
                id: "crop",
                icon: "crop",
                tip: screenshot_label(),
                action: ComposerAction::Screenshot,
            },
            ComposerButton {
                id: "mute",
                icon: if self.muted {
                    "volume-x"
                } else {
                    "volume-x-alt"
                },
                tip: "切换会话提示音",
                action: ComposerAction::Mute,
            },
        ]
    }

    fn composer_input_buttons(&self) -> Vec<ComposerButton> {
        let lang = self.book.language;
        let demo = self.book.sessions[self.selected].config.is_local_demo();
        let (voice_icon, voice_tip) = match &self.voice {
            VoiceInput::Idle => ("mic", Key::VoiceMicIdle),
            VoiceInput::Starting { .. } => ("loader-circle", Key::VoiceMicStarting),
            VoiceInput::Recording { .. } => ("square", Key::VoiceMicRecording),
            VoiceInput::Stopping { .. } => ("loader-circle", Key::VoiceMicStopping),
            VoiceInput::Transcribing { .. } => ("loader-circle", Key::VoiceMicTranscribing),
        };
        let mut buttons = vec![
            ComposerButton {
                id: "mic",
                icon: voice_icon,
                tip: i18n::t(lang, voice_tip),
                action: ComposerAction::Mic,
            },
            ComposerButton {
                id: "send",
                icon: "arrow-up-circle",
                tip: self.send_tip(),
                action: ComposerAction::Send,
            },
            ComposerButton {
                id: "attach",
                icon: "plus-circle",
                tip: i18n::t(
                    lang,
                    if demo {
                        Key::AttachmentAddDemo
                    } else {
                        Key::AttachmentAdd
                    },
                ),
                action: ComposerAction::Attach,
            },
            ComposerButton {
                id: "ai-config",
                icon: "sliders-horizontal",
                tip: "对话 AI 配置",
                action: ComposerAction::AiConfig,
            },
            ComposerButton {
                id: "session-manage",
                icon: "git-branch",
                tip: if self.book.is_repo_session(self.selected) {
                    "会话管理（分支／委派／同伴）"
                } else {
                    "会话管理（委派／同伴）"
                },
                action: ComposerAction::Manage,
            },
            ComposerButton {
                id: "summary",
                icon: "file-text",
                tip: "手动摘要（本地摘录，不删除历史）",
                action: ComposerAction::Summary,
            },
        ];
        if self.book.is_repo_session(self.selected)
            && self.book.sessions[self.selected].worktree.is_some()
        {
            buttons.push(ComposerButton {
                id: "merge-worktree",
                icon: "git-merge",
                tip: "手动合并此会话的 worktree",
                action: ComposerAction::Merge,
            });
        }
        buttons
    }

    /// Flexbox rail: vertical main axis, wrap into horizontal columns. The first column
    /// stays on the outer edge; extra columns grow inward and take width from the input.
    fn composer_buttons(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        buttons: &[ComposerButton],
        size: f32,
        rail: ComposerRail,
    ) {
        if buttons.is_empty() {
            return;
        }
        let spacing = ui.spacing().item_spacing;
        let button = size * art.scale;
        let rows = flex_rows(rail.height, button, spacing.y);
        let columns = flex_columns(buttons.len(), rows);
        ui.allocate_ui_with_layout(
            Vec2::new(rail.width, rail.height),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                let order: Vec<usize> = if rail.align_right {
                    (0..columns).rev().collect()
                } else {
                    (0..columns).collect()
                };
                for column in order {
                    ui.allocate_ui_with_layout(
                        Vec2::new(button, rail.height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let start = column * rows;
                            let end = (start + rows).min(buttons.len());
                            if start >= end {
                                return;
                            }
                            for spec in &buttons[start..end] {
                                let response =
                                    art.flow_button(ui, spec.id, spec.icon, size, spec.tip);
                                if spec.action == ComposerAction::Mute {
                                    crate::a11y::toggle(&response, spec.tip, self.muted);
                                } else if spec.action == ComposerAction::Send
                                    && !self.composer_has_content()
                                {
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            false,
                                            spec.tip,
                                        )
                                    });
                                }
                                self.composer_action(ui.ctx(), art.scale, *spec, &response);
                            }
                        },
                    );
                }
            },
        );
    }

    fn composer_action(
        &mut self,
        ctx: &egui::Context,
        scale: f32,
        spec: ComposerButton,
        response: &egui::Response,
    ) {
        match spec.action {
            ComposerAction::Share => {
                if let Some(action) = share_menu(
                    response,
                    ShareScope::Session,
                    self.image_job.is_none(),
                    scale,
                ) {
                    self.share(ctx, action, None);
                }
            }
            ComposerAction::Screenshot => {
                if response.clicked() {
                    self.request_window_screenshot(ctx);
                }
            }
            ComposerAction::Mute => {
                if response.clicked() {
                    self.muted = !self.muted;
                }
            }
            ComposerAction::Mic => {
                if response.clicked() {
                    self.toggle_voice(ctx);
                }
            }
            ComposerAction::Send => {
                if response.clicked() && self.composer_has_content() {
                    self.send_draft(ctx);
                }
            }
            ComposerAction::Attach => {
                if response.clicked() {
                    self.pick_attachments(ctx);
                }
            }
            ComposerAction::AiConfig => self.config_menu(response, scale),
            ComposerAction::Manage => {
                if response.clicked() {
                    self.controls.dialog = Some(Dialog::Manage);
                }
            }
            ComposerAction::Summary => {
                if response.clicked() {
                    match self.book.compact(self.selected, &mut *self.store) {
                        Ok(true) => {
                            self.status = "已生成本地摘录摘要；完整历史不变".into();
                            self.persist_sessions();
                        }
                        Ok(false) => self.status = "还没有可摘要的历史".into(),
                        Err(error) => self.status = error.into(),
                    }
                }
            }
            ComposerAction::Merge => {
                if response.clicked() {
                    if !session_worktree::available() {
                        self.status = "浏览器不能合并本机 Git worktree，请使用原生 Ziel".into();
                    } else if self.book.sessions[self.selected].worktree.is_none() {
                        self.status = "当前会话没有独立 worktree".into();
                    } else {
                        self.controls.dialog = Some(Dialog::Merge {
                            session: self.selected,
                        });
                    }
                }
            }
        }
    }

    fn share(&mut self, ctx: &egui::Context, action: ShareAction, pair: Option<usize>) {
        let all;
        let pairs = &self.conversations[self.conversation_index()].pairs;
        let pairs = match pair {
            Some(index) => match pairs.get(index) {
                Some(pair) => std::slice::from_ref(pair),
                None => return,
            },
            None if matches!(action, ShareAction::Text | ShareAction::Markdown) => {
                let thread = self.book.sessions[self.selected].thread().id;
                let loaded = self
                    .store
                    .len(thread)
                    .and_then(|end| self.store.page(thread, end, end));
                let pairs = match loaded {
                    Ok(pairs) => pairs,
                    Err(error) => {
                        self.status = format!("无法读取完整历史：{error}").into();
                        return;
                    }
                };
                all = pairs.into_iter().map(Pair::from).collect::<Vec<_>>();
                &all
            }
            None => pairs.as_slice(),
        };
        match action {
            ShareAction::Text => {
                ctx.copy_text(
                    pairs
                        .iter()
                        .map(|pair| format!("{}\n\n{}", pair.question, pair.answer))
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                );
                self.status = "已复制纯文本".into();
            }
            ShareAction::Markdown => {
                ctx.copy_text(
                    pairs
                        .iter()
                        .map(|pair| {
                            format!("## 问题\n\n{}\n\n## 回答\n\n{}", pair.question, pair.answer)
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n---\n\n"),
                );
                self.status = "已复制 Markdown".into();
            }
            ShareAction::Image => match pair {
                Some(_) => {
                    self.start_pair_export(ctx, pairs[0].question.clone(), pairs[0].answer.clone())
                }
                None => self.request_window_screenshot(ctx),
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_pair_export(&mut self, ctx: &egui::Context, question: String, answer: String) {
        let (sender, receiver) = mpsc::channel();
        let fonts = self.fonts.clone();
        let colors = self.palette();
        let worker_ctx = ctx.clone();
        self.status = match std::thread::Builder::new().spawn(move || {
            let result = pair_export::save(fonts, colors, question, answer);
            let _ = sender.send(result);
            worker_ctx.request_repaint();
        }) {
            Ok(_) => {
                self.image_job = Some(ImageJob {
                    kind: ImageKind::Pair,
                    result: receiver,
                });
                ctx.request_repaint();
                "正在生成对话图…".into()
            }
            Err(error) => format!("无法开始生成对话图：{error}").into(),
        };
    }

    #[cfg(target_arch = "wasm32")]
    fn start_pair_export(&mut self, ctx: &egui::Context, question: String, answer: String) {
        self.status = match pair_export::export(ctx, self.palette(), question, answer) {
            Ok(image) => Notice::SavedImage(ImageKind::Pair, image),
            Err(error) => format!("生成对话图失败：{error}").into(),
        };
    }

    fn request_window_screenshot(&mut self, ctx: &egui::Context) {
        if self.image_job.is_some() {
            return;
        }
        let (sender, result) = mpsc::channel();
        self.image_job = Some(ImageJob {
            kind: ImageKind::Screenshot,
            result,
        });
        self.status = "正在截图…".into();
        let repaint = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
            egui::ScreenshotCallback::new(move |shot| {
                let _ = sender.send(image_output::save_screenshot(&shot));
                repaint.request_repaint();
            }),
        ));
    }

    fn poll_image_job(&mut self) {
        let Some(job) = &self.image_job else {
            return;
        };
        let operation = match job.kind {
            ImageKind::Pair => "生成对话图",
            ImageKind::Screenshot => "截图",
        };
        self.status = match job.result.try_recv() {
            Ok(Ok(path)) => Notice::SavedImage(job.kind, path),
            Ok(Err(error)) => format!("{operation}失败：{error}").into(),
            Err(mpsc::TryRecvError::Disconnected) => format!("{operation}意外中止").into(),
            Err(mpsc::TryRecvError::Empty) => return,
        };
        self.image_job = None;
    }

    fn paint_panes(&mut self, ui: &mut egui::Ui, art: &Art<'_>, bounds: Rect) {
        self.terminal_pane_rects.clear();
        self.pane_bounds = Rect::from_min_size(
            Pos2::new(
                (bounds.min.x - art.origin.x) / art.scale,
                (bounds.min.y - art.origin.y) / art.scale,
            ),
            bounds.size() / art.scale,
        );
        // Move the dock out while rendering: the tab viewer needs `&mut self` for the
        // chat/terminal/file views, which cannot coexist with borrowing the dock out of
        // `self.panes`. It is restored right after the dock area is drawn.
        let mut dock = self.panes.take_dock();
        let style = dock_style(ui, art);
        let outer_clip = ui.clip_rect();
        let focused_rect = ui
            .scope_builder(
                egui::UiBuilder::new().id_salt("pane-dock").max_rect(bounds),
                |ui| {
                    ui.shrink_clip_rect(bounds);
                    let mut viewer = PaneViewer { harness: self, art };
                    DockArea::new(&mut dock)
                        .style(style)
                        .show_add_buttons(false)
                        .show_add_popup(false)
                        .show_close_buttons(true)
                        .show_leaf_close_all_buttons(false)
                        .show_leaf_collapse_buttons(false)
                        .show_secondary_button_hint(false)
                        .tab_context_menus(false)
                        // egui_dock's arrangement gestures: drag a tab onto another
                        // pane (or its edge preview) to move/re-split it, and drag
                        // separators to resize. Floating windows stay disabled.
                        .draggable_tabs(true)
                        .allowed_splits(AllowedSplits::All)
                        .show_inside(ui, &mut viewer);
                    dock.find_active_focused().map(|(rect, _)| rect)
                },
            )
            .inner;
        self.panes.put_dock(dock);
        // egui_dock removes the tab itself, so only run the shared cleanup when
        // the tab is actually gone. The list is filled by close events during
        // the draw (close button, middle click, context menu), not by a
        // per-frame comparison of the whole dock.
        for (id, content) in std::mem::take(&mut self.pending_dock_closes) {
            if self.panes.content_of(id).is_none() {
                self.release_tab_state(id, &content);
            }
        }
        self.panes.record_layout(art.origin, art.scale);
        // A click whose terminal tab was not drawn this frame (tab switched or
        // pane closed) must not leak into a later pane or frame. While the tab
        // is drawn the anchor stays so the popup can survive across frames.
        if let Some((id, _)) = self.terminal_context_click
            && !self
                .terminal_pane_rects
                .iter()
                .any(|(pane_id, _)| *pane_id == id)
        {
            self.terminal_context_click = None;
            self.terminal_menu_fresh = false;
        }
        ui.set_clip_rect(outer_clip);
        if let Some(pointer) = ui.ctx().input(|input| input.pointer.hover_pos())
            && let Some(cursor) = self.panes.resize_cursor(pointer, art.scale)
        {
            ui.ctx().set_cursor_icon(cursor);
        }
        if let Some(rect) = focused_rect {
            self.panes.record_focus(rect, art.origin, art.scale);
            paint_focus_glow(
                ui.painter(),
                rect,
                10. * art.scale,
                Color32::from_rgba_unmultiplied(154, 205, 50, 96),
            );
            ui.painter().rect_stroke(
                rect,
                0,
                Stroke::new(2. * art.scale, art.colors.ink),
                StrokeKind::Inside,
            );
        }
        if let Some(content) = self.pending_view.take() {
            self.focus_prompt_editor = match content {
                PaneContent::PromptEditor(prompt) => Some(prompt),
                _ => None,
            };
            self.panes.show_view(content, self.pane_bounds);
            ui.ctx().request_repaint();
        }
        // Persist this frame's dock arrangement. Dragging a separator defers
        // the write until the pointer is released.
        self.sync_layout(ui.ctx());
        self.flush_layout(ui.ctx());
    }

    fn paint_work_pane(
        &self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        content: &PaneContent,
    ) {
        ui.painter().rect_filled(screen, 0, art.colors.paper);
        let label = match content {
            PaneContent::Diff => "diff",
            PaneContent::Usage => "Usage",
            _ => return,
        };
        ui.painter().text(
            screen.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(36. * art.font_scale),
            art.colors.ink,
        );
        // The placeholder is painted, so expose it as its own label node;
        // otherwise an agent opening Diff/Usage sees an empty pane.
        crate::a11y::painted_label(ui, ui.scope_id().with("work-pane-label"), screen, label);
    }

    fn paint_files(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect, pane_id: u64) {
        let lang = self.book.language;
        let root = self.workspace_root(self.selected);
        if let Some(root) = root.as_ref() {
            self.ensure_file_tree(root);
        }
        let tree = root
            .as_ref()
            .and_then(|root| self.controls.file_trees.get(root));
        // Expansion/selection/scroll are per Files tab, so key them by
        // `(session root thread, tab id)`. Sharing one state per workspace root
        // would drag every Files view in every pane along when one folder is
        // toggled.
        let thread = self.book.sessions[self.selected].thread().id;
        let state_key = (thread, pane_id);
        // The tree state is taken out for the frame so the buttons, the tree
        // view and `self`'s other borrows can coexist; it is put back below.
        let mut tree_state = root.as_ref().map(|_| {
            self.controls
                .file_tree_states
                .remove(&state_key)
                .unwrap_or_default()
        });
        let mut picked = None;
        let context_click = self.tree_context_click;
        let mut context_consumed = false;
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("files-view", state_key))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                picked = egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        let button_tree = tree.and_then(|result| result.as_ref().ok());
                        ui.horizontal(|ui| {
                            ui.heading(i18n::t(lang, Key::ViewFiles));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let collapse = art.flow_button(
                                        ui,
                                        "files-collapse-all",
                                        "chevrons-down-up",
                                        20.,
                                        i18n::t(lang, Key::FileTreeCollapseAll),
                                    );
                                    if collapse.clicked()
                                        && let (Some(tree), Some(state)) =
                                            (button_tree, tree_state.as_mut())
                                    {
                                        set_all_open(tree, state, false);
                                    }
                                    let expand = art.flow_button(
                                        ui,
                                        "files-expand-all",
                                        "chevrons-up-down",
                                        20.,
                                        i18n::t(lang, Key::FileTreeExpandAll),
                                    );
                                    if expand.clicked()
                                        && let (Some(tree), Some(state)) =
                                            (button_tree, tree_state.as_mut())
                                    {
                                        set_all_open(tree, state, true);
                                    }
                                },
                            );
                        });
                        if root.is_none() {
                            ui.weak(i18n::t(lang, Key::FileTreeUnavailable));
                            return None;
                        }
                        let tree = match tree {
                            Some(Ok(tree)) => tree,
                            Some(Err(error)) => {
                                ui.weak(i18n::t(lang, Key::FileTreeUnavailable))
                                    .on_hover_text(error);
                                return None;
                            }
                            None => {
                                ui.weak(i18n::t(lang, Key::FileTreeUnavailable));
                                return None;
                            }
                        };
                        if tree.children.is_empty() {
                            ui.weak(i18n::t(lang, Key::FileTreeEmpty));
                            return None;
                        }
                        let opened = std::cell::RefCell::new(None::<String>);
                        let rows = std::cell::RefCell::new(Vec::<(Rect, String)>::new());
                        let a11y_rows = std::cell::RefCell::new(Vec::<A11yTreeRow>::new());
                        let tree_id = ui.make_persistent_id(("files-tree", state_key));
                        let menu_key = tree_id.with("menu-file");
                        let tree_ctx = TreeCtx {
                            art,
                            rows: &rows,
                            a11y_rows: &a11y_rows,
                            default_open: self.book.file_tree_default,
                        };
                        egui::ScrollArea::vertical()
                            .id_salt(("files-scroll", state_key))
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                let actions = if let Some(state) = tree_state.as_mut() {
                                    let (_, actions) = TreeView::new(tree_id)
                                        .allow_drag_and_drop(false)
                                        .default_node_height(Some(art.sidebar_row_height(26.)))
                                        .fill_available_height(false)
                                        .show_state(ui, state, |builder| {
                                            show_file_tree(tree, builder, &tree_ctx, 0);
                                        });
                                    actions
                                } else {
                                    Vec::new()
                                };
                                for action in actions {
                                    if let TreeAction::Activate(activate) = action {
                                        for path in activate.selected {
                                            // Markdown keeps its rendered view; every
                                            // other text file opens in the editor.
                                            *opened.borrow_mut() = Some(path);
                                        }
                                    }
                                }
                                // `egui_ltreeview` 0.10 draws rows without
                                // AccessKit nodes. Overlay a focusable tree item
                                // on each visible row so AT-SPI/UIA clients can
                                // read the tree and activate rows semantically.
                                let row_actions = {
                                    let rows = a11y_rows.borrow();
                                    expose_file_tree_rows(ui, tree_id, &rows, |path| {
                                        tree_state.as_ref().is_some_and(|state| {
                                            state.selected().iter().any(|item| item == path)
                                        })
                                    })
                                };
                                for action in row_actions {
                                    match action {
                                        FileRowAction::Open(path) => {
                                            *opened.borrow_mut() = Some(path);
                                        }
                                        FileRowAction::SetOpen(path, open) => {
                                            if let Some(state) = tree_state.as_mut() {
                                                state.set_openness(path, open);
                                            }
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                }
                                let secondary_now = context_click.is_some();
                                if let Some(pointer) = context_click
                                    && let Some((row, file)) = rows
                                        .borrow()
                                        .iter()
                                        .find(|(rect, _)| rect.contains(pointer))
                                        .map(|(rect, file)| (*rect, file.clone()))
                                {
                                    ui.data_mut(|data| {
                                        data.insert_temp(menu_key, file);
                                        data.insert_temp(menu_key.with("rect"), row);
                                    });
                                    context_consumed = true;
                                }
                                if let Some(file) =
                                    ui.data(|data| data.get_temp::<String>(menu_key))
                                {
                                    let row = ui
                                        .data(|data| data.get_temp::<Rect>(menu_key.with("rect")))
                                        .unwrap_or(screen);
                                    let menu_row = ui.interact(
                                        row,
                                        ui.make_persistent_id(("files-menu-row", file.clone())),
                                        egui::Sense::click(),
                                    );
                                    menu_row.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            i18n::t(lang, Key::OpenFile),
                                        )
                                    });
                                    let shown = styled_context_menu(
                                        &menu_row,
                                        secondary_now,
                                        art.scale,
                                        |ui| {
                                            if ui.button(i18n::t(lang, Key::OpenFile)).clicked() {
                                                *opened.borrow_mut() = Some(file.clone());
                                                ui.data_mut(|data| {
                                                    data.remove_temp::<String>(menu_key);
                                                });
                                                ui.close();
                                            }
                                        },
                                    );
                                    if shown.is_none() && !secondary_now {
                                        ui.data_mut(|data| {
                                            data.remove_temp::<String>(menu_key);
                                        });
                                    }
                                }
                            });
                        opened.into_inner()
                    })
                    .inner;
            },
        );
        if let Some(relative) = picked {
            self.open_workspace_file(&relative);
        }
        if let Some(state) = tree_state {
            self.controls.file_tree_states.insert(state_key, state);
        }
        if context_consumed {
            self.tree_context_click = None;
        }
    }

    fn open_workspace_file(&mut self, relative: &str) {
        let lang = self.book.language;
        let Some(root) = self.workspace_root(self.selected) else {
            self.status = i18n::t(lang, Key::FileTreeUnavailable).into();
            return;
        };
        let path = root.join(relative);
        if is_markdown(relative) {
            if self.markdown_docs.contains_key(&path) {
                self.request_view(PaneContent::Markdown(path));
                return;
            }
            match read_markdown(&root, &path, lang) {
                Ok(text) => {
                    self.markdown_docs.insert(path.clone(), Ok(text));
                    self.request_view(PaneContent::Markdown(path));
                }
                Err(error) => self.status = error.into(),
            }
            return;
        }
        if self.editor_docs.contains_key(&path) {
            self.request_view(PaneContent::Editor(path));
            return;
        }
        match editor::read(&root, &path, lang) {
            Ok(doc) => {
                self.editor_docs.insert(path.clone(), Ok(doc));
                self.request_view(PaneContent::Editor(path));
            }
            Err(error) => self.status = error.into(),
        }
    }

    /// Renders the bundled adapter authoring guide with the same Markdown/math
    /// pipeline as files and answers. Every Rhai-backed API section uses this
    /// one painter so its documentation stays discoverable and current.
    fn paint_adapter_guide(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        salt: &'static str,
        title: Key,
        guide: &'static str,
    ) {
        let lang = self.book.language;
        let scroll_id = ui.make_persistent_id(salt);
        ui.scope_builder(
            egui::UiBuilder::new().id_salt(salt).max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        ui.heading(i18n::t(lang, title));
                        let mut caches = markdown::MarkdownCaches {
                            markdown: &mut self.md_cache,
                            mermaid: &mut self.mermaid,
                            math: &self.math,
                            code: &self.code,
                            code_theme: self.book.code_theme,
                            favicons: &mut self.favicons,
                        };
                        markdown::show_scrollable(ui, art, lang, &mut caches, scroll_id, guide);
                    });
            },
        );
    }

    fn paint_web_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "web-adapter-guide",
            Key::WebAdapterGuide,
            crate::websearch::ADAPTER_GUIDE,
        );
    }

    /// Renders the speech adapter guide with the shared Markdown pipeline.
    fn paint_voice_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "voice-adapter-guide",
            Key::VoiceAdapterGuide,
            crate::voice::VOICE_GUIDE,
        );
    }

    fn paint_image_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "image-adapter-guide",
            Key::ImageAdapterGuide,
            crate::vision::ADAPTER_GUIDE,
        );
    }

    fn paint_doc_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "doc-adapter-guide",
            Key::DocAdapterGuide,
            crate::documents::ADAPTER_GUIDE,
        );
    }

    /// Code/text editor tab. Save errors stay in the status line; a successful
    /// save only clears the dirty marker and confirms in the status line.
    fn paint_editor(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect, path: &Path) {
        let lang = self.book.language;
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("editor-view", path))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| match self.editor_docs.get_mut(path) {
                        Some(Ok(doc)) => {
                            let save = editor::show(
                                ui,
                                art,
                                lang,
                                path,
                                doc,
                                editor::EditorPaint {
                                    highlighter: &self.code,
                                    theme: self.book.code_theme,
                                    font_size: self.book.font_size,
                                    wrap: self.book.editor_wrap,
                                },
                            );
                            if save {
                                match editor::save(path, &doc.text) {
                                    Ok(()) => {
                                        doc.mark_saved();
                                        self.status = i18n::t(lang, Key::EditorSaved).into();
                                    }
                                    Err(error) => {
                                        self.status = format!(
                                            "{}：{error}",
                                            i18n::t(lang, Key::EditorSaveFailed)
                                        )
                                        .into();
                                    }
                                }
                            }
                        }
                        Some(Err(error)) => {
                            ui.weak(i18n::t(lang, Key::EditorUnavailable))
                                .on_hover_text(error.as_str());
                        }
                        None => {
                            ui.weak(i18n::t(lang, Key::EditorUnavailable));
                        }
                    });
            },
        );
    }

    fn paint_markdown(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect, path: &Path) {
        let title = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Markdown")
            .to_owned();
        let scroll_id = ui.make_persistent_id(("markdown-scroll", path));
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("markdown-view", path))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        ui.heading(title);
                        ui.weak(path.display().to_string());
                        ui.separator();
                        match self.markdown_docs.get(path) {
                            Some(Ok(text)) if !text.is_empty() => {
                                let mut caches = markdown::MarkdownCaches {
                                    markdown: &mut self.md_cache,
                                    mermaid: &mut self.mermaid,
                                    math: &self.math,
                                    code: &self.code,
                                    code_theme: self.book.code_theme,
                                    favicons: &mut self.favicons,
                                };
                                markdown::show_scrollable(
                                    ui,
                                    art,
                                    self.book.language,
                                    &mut caches,
                                    scroll_id,
                                    text,
                                );
                            }
                            Some(Ok(_)) => {
                                ui.weak(i18n::t(self.book.language, Key::FileTreeEmpty));
                            }
                            Some(Err(error)) => {
                                ui.label(error.as_str());
                            }
                            None => {
                                ui.weak(i18n::t(self.book.language, Key::MarkdownReadFailed));
                            }
                        }
                    });
            },
        );
    }

    fn main_view_actions(&mut self, ui: &mut egui::Ui, art: &Art<'_>, size: Vec2) {
        let c = art.colors;
        let lang = self.book.language;
        let bounds = split_toolbar_bounds(size);
        let toolbar = art.rect(bounds);
        // egui_dock decides whether to focus a leaf by checking
        // `Context::layer_id_at(pos) == its own layer`. That hit-test only sees
        // an Area's rect, and `ui.interact` does not grow it, so without this
        // the Area rect stayed empty and the dock treated the toolbar's empty
        // background as its own surface, focusing the pane underneath. Grow the
        // Area to the toolbar so the whole floating control blocks the dock.
        ui.expand_to_include_rect(toolbar);
        // Claim the whole background so a click that misses a button is
        // swallowed here instead of focusing the pane underneath. `CLICK` (not
        // `click()`) keeps this invisible blocker out of the accessibility tree.
        ui.interact(
            toolbar,
            ui.scope_id().with("main-view-actions-bg"),
            Sense::CLICK,
        );
        // Hard offset block shadow: the toolbar reads as a printed card laid on
        // the pane, with no blur.
        ui.painter().rect_filled(
            toolbar.translate(Vec2::new(3., 3.) * art.scale),
            art.radius(0.),
            art.colors.shadow,
        );
        art.round(ui, bounds, 0., c.sidebar);
        ui.painter().rect_stroke(
            toolbar,
            art.radius(0.),
            Stroke::new(2. * art.scale, c.ink),
            StrokeKind::Inside,
        );
        let columns = art.button(
            ui,
            "split-horizontal",
            "columns",
            [bounds[0] + 11., 23., 24., 24.],
            "左右分屏",
        );

        let rows = art.button(
            ui,
            "split-vertical",
            "rows",
            [bounds[0] + 11., 58., 24., 24.],
            "上下分屏",
        );
        // A plain click opens the view picker for the natural direction; the right-click
        // menu offers both directions. Every choice asks which view the new pane shows,
        // so a split never silently assumes Diff.
        if columns.clicked() {
            self.open_pick_view(Direction::Right);
        }
        if rows.clicked() {
            self.open_pick_view(Direction::Down);
        }
        show_context_menu(&columns, art.scale, |ui| {
            for (key, direction) in [
                (Key::SplitLeft, Direction::Left),
                (Key::SplitRight, Direction::Right),
            ] {
                if ui.button(i18n::t(lang, key)).clicked() {
                    self.open_pick_view(direction);
                    ui.close();
                }
            }
        });
        show_context_menu(&rows, art.scale, |ui| {
            for (key, direction) in [
                (Key::SplitUp, Direction::Up),
                (Key::SplitDown, Direction::Down),
            ] {
                if ui.button(i18n::t(lang, key)).clicked() {
                    self.open_pick_view(direction);
                    ui.close();
                }
            }
        });
    }
}

/// Logical bounds of the rounded background that hosts the two split buttons in
/// the top-right of the main view. The foreground Area's hit rect and the painted
/// background both come from here so they cannot drift apart.
fn split_toolbar_bounds(size: Vec2) -> [f32; 4] {
    [size.x - 61., 13., 47., 77.]
}

/// Bauhaus mark for the header band: a red circle, a blue square and a yellow
/// triangle followed by a short ink rule. Purely decorative, so it is painted
/// on its own non-interactive foreground layer: it never registers a widget and
/// never participates in hit testing.
fn paint_header_marks(ctx: &egui::Context, art: &Art<'_>) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("header-marks"),
    ));
    let scale = art.scale;
    let size = 16. * scale;
    let center_y = art.at(0., 21.).y;
    // Clear of the window controls, which occupy the left of the band.
    let x = art.at(168., 0.).x;
    let gap = 26. * scale;
    painter.circle_filled(Pos2::new(x, center_y), size / 2., art.colors.accent);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(x + gap, center_y), Vec2::splat(size * 0.86)),
        0,
        art.colors.accent_secondary,
    );
    let apex = Pos2::new(x + gap * 2., center_y - size / 2.);
    let base_left = Pos2::new(x + gap * 2. - size / 2., center_y + size / 2.);
    let base_right = Pos2::new(x + gap * 2. + size / 2., center_y + size / 2.);
    painter.add(egui::Shape::convex_polygon(
        vec![apex, base_right, base_left],
        art.colors.accent_tertiary,
        Stroke::NONE,
    ));
    let rule_left = x + gap * 2. + 22. * scale;
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(rule_left, center_y - scale),
            Pos2::new(rule_left + 64. * scale, center_y + scale),
        ),
        0,
        art.colors.ink,
    );
}

/// Display title for a pane view. Shared by the dock tab bar and the browser's
/// lightweight ARIA tree so both name a tab identically.
pub(crate) fn pane_content_title(harness: &Harness, content: &PaneContent) -> String {
    let lang = harness.book.language;
    match content {
        PaneContent::Markdown(path) | PaneContent::Editor(path) => {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                return name.to_owned();
            }
        }
        PaneContent::AdapterScript(script) => {
            if let Some(name) = script.title(&harness.book) {
                return name;
            }
        }
        PaneContent::PromptEditor(prompt) => return prompt.title(lang).to_owned(),
        _ => {}
    }
    let key = match content {
        PaneContent::Conversation => Key::ViewConversation,
        PaneContent::Diff => Key::ViewDiff,
        PaneContent::Usage => Key::ViewUsage,
        PaneContent::Terminal => Key::ViewTerminal,
        PaneContent::Files => Key::ViewFiles,
        PaneContent::Markdown(_) => Key::ViewMarkdown,
        PaneContent::Editor(_) | PaneContent::AdapterScript(_) | PaneContent::PromptEditor(_) => {
            Key::ViewEditor
        }
        PaneContent::WebGuide => Key::WebAdapterGuide,
        PaneContent::VoiceGuide => Key::VoiceAdapterGuide,
        PaneContent::ImageGuide => Key::ImageAdapterGuide,
        PaneContent::DocGuide => Key::DocAdapterGuide,
    };
    i18n::t(lang, key).to_owned()
}

/// Draws each dock tab's body. It owns a mutable `Harness` borrow so the conversation,
/// terminal and file views can use the same code paths as the rest of the app.
struct PaneViewer<'a, 'b> {
    harness: &'a mut Harness,
    art: &'a Art<'b>,
}

impl PaneViewer<'_, '_> {
    fn title_for(&self, content: &PaneContent) -> WidgetText {
        pane_content_title(self.harness, content).into()
    }
}

impl TabViewer for PaneViewer<'_, '_> {
    type Tab = Pane;

    fn id(&mut self, tab: &mut Pane) -> Id {
        Id::unique(("pane-tab", tab.id))
    }

    fn title(&mut self, tab: &mut Pane) -> WidgetText {
        self.title_for(&tab.content)
    }

    /// Views that manage scrolling internally keep their toolbars outside
    /// the scroll region instead of scrolling the whole tab body.
    fn scroll_bars(&self, tab: &Pane) -> [bool; 2] {
        match tab.content {
            PaneContent::Conversation
            | PaneContent::Files
            | PaneContent::Markdown(_)
            | PaneContent::Editor(_)
            | PaneContent::AdapterScript(_)
            | PaneContent::PromptEditor(_)
            | PaneContent::WebGuide
            | PaneContent::VoiceGuide
            | PaneContent::ImageGuide
            | PaneContent::DocGuide => [false, false],
            PaneContent::Diff | PaneContent::Usage | PaneContent::Terminal => [false, true],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Pane) {
        let body = ui.max_rect();
        match &tab.content {
            PaneContent::Conversation => {
                let left = (body.left() - self.art.origin.x) / self.art.scale;
                let top = (body.top() - self.art.origin.y) / self.art.scale;
                let right = (body.right() - self.art.origin.x) / self.art.scale;
                let bottom = (body.bottom() - self.art.origin.y) / self.art.scale;
                let layout = WindowLayout::in_pane(Vec2::new(right, bottom), left, right, top);
                self.harness.chat(ui, self.art, layout);
            }
            PaneContent::Diff => {
                if self.harness.book.is_repo_session(self.harness.selected) {
                    self.harness
                        .paint_work_pane(ui, self.art, body, &tab.content)
                } else {
                    // A Diff pane opened on a repository node must not keep
                    // showing Git content after switching to a plain node or
                    // Chat session; the tab remains for an easy switch back.
                    ui.painter().rect_filled(body, 0, self.art.colors.paper);
                    let reason = i18n::t(self.harness.book.language, Key::DiffRepoOnly);
                    ui.painter().text(
                        body.center(),
                        egui::Align2::CENTER_CENTER,
                        reason,
                        egui::FontId::proportional(18. * self.art.font_scale),
                        self.art.colors.muted,
                    );
                    crate::a11y::painted_label(
                        ui,
                        ui.scope_id().with("diff-unavailable"),
                        body,
                        reason,
                    );
                }
            }
            PaneContent::Usage => self
                .harness
                .paint_work_pane(ui, self.art, body, &tab.content),
            PaneContent::Files => self.harness.paint_files(ui, self.art, body, tab.id),
            PaneContent::Markdown(path) => self.harness.paint_markdown(ui, self.art, body, path),
            PaneContent::Editor(path) => self.harness.paint_editor(ui, self.art, body, path),
            PaneContent::AdapterScript(script) => self
                .harness
                .paint_adapter_script(ui, self.art, body, *script),
            PaneContent::PromptEditor(prompt) => self
                .harness
                .paint_prompt_editor(ui, self.art, body, tab.id, *prompt),
            PaneContent::WebGuide => self.harness.paint_web_guide(ui, self.art, body),
            PaneContent::VoiceGuide => self.harness.paint_voice_guide(ui, self.art, body),
            PaneContent::ImageGuide => self.harness.paint_image_guide(ui, self.art, body),
            PaneContent::DocGuide => self.harness.paint_doc_guide(ui, self.art, body),
            PaneContent::Terminal => {
                self.harness.terminal_pane_rects.push((tab.id, body));
                let dark = self.harness.effective_dark();
                let lang = self.harness.book.language;
                let draft = self
                    .harness
                    .terminal_drafts
                    .get(&tab.id)
                    .cloned()
                    .unwrap_or_default();
                let art = self.art;
                let session = self
                    .harness
                    .terminals
                    .entry(tab.id)
                    .or_insert_with(|| terminal::Session::new(ui.ctx(), dark, &draft, lang));
                // Scope the terminal to this tab body so egui_xterm sizes its grid to the
                // pane, not the whole window.
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt(("terminal", tab.id))
                        .max_rect(body),
                    |ui| {
                        ui.shrink_clip_rect(body);
                        ui.painter().rect_filled(
                            body,
                            0,
                            if dark {
                                Color32::from_rgb(18, 20, 24)
                            } else {
                                art.colors.paper
                            },
                        );
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::same((12. * art.scale) as i8))
                            .show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                session.show(ui, dark, lang);
                            });
                    },
                );

                let menu_anchor = match self.harness.terminal_context_click {
                    Some((id, pos)) if id == tab.id => Some(pos),
                    _ => None,
                };
                let mut paste = false;
                let mut settings = false;
                let mut menu_shown = false;
                if let Some(pos) = menu_anchor {
                    let menu_id = Id::unique(("terminal-content-menu", tab.id));
                    let anchor =
                        ui.interact(Rect::from_pos(pos), menu_id.with("anchor"), Sense::hover());
                    let popup = egui::Popup::menu(&anchor);
                    // Force the popup open only on the frame that claimed the
                    // right-click; afterwards egui's open memory keeps it alive
                    // and its own outside-click handling closes it.
                    let popup = if self.harness.terminal_menu_fresh {
                        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
                    } else {
                        popup
                    };
                    menu_shown = crate::styled_menu(popup, art.scale, |ui| {
                        if ui
                            .button(i18n::t(lang, Key::TerminalMenuSettings))
                            .clicked()
                        {
                            settings = true;
                            ui.close();
                        }
                        if ui.button(i18n::t(lang, Key::TerminalMenuPaste)).clicked() {
                            paste = true;
                            ui.close();
                        }
                    })
                    .is_some();
                    self.harness.terminal_menu_fresh = false;
                }
                if paste {
                    if let Some(session) = self.harness.terminals.get_mut(&tab.id) {
                        session.paste(ui.ctx());
                    }
                    self.harness.terminal_context_click = None;
                }
                if settings {
                    self.harness.terminal_settings = Some(tab.id);
                    self.harness.terminal_context_click = None;
                    ui.ctx().request_repaint();
                } else if menu_anchor.is_some() && !menu_shown {
                    // The popup closed itself (outside click or Esc).
                    self.harness.terminal_context_click = None;
                }
            }
        }
    }

    fn is_closeable(&self, tab: &Pane) -> bool {
        !tab.content.is_conversation()
    }

    fn closeable(&mut self, tab: &mut Pane) -> bool {
        !tab.content.is_conversation()
    }

    fn on_tab_button(&mut self, tab: &mut Pane, response: &egui::Response) {
        // Expose the same stable pane id used by `harness_pane` to external
        // accessibility clients. A screen reader hears the title with the
        // description, and an agent can correlate an AT-SPI tab/close button
        // with the id reported by `harness_pane list`.
        let description = format!(
            "pane id={} view={}",
            tab.id,
            crate::pane_control::view_name(&tab.content)
        );
        crate::a11y::describe(response, &description);
        let close_id = response.id.with("close-button");
        response
            .ctx
            .accesskit_node_builder(close_id, |node| node.set_description(description));
        // egui_dock's regular close button removes the tab without calling
        // `on_close`. The close button was already interacted with this frame;
        // read its response directly so pointer and AccessKit clicks share the
        // same path, without scanning every tab each frame.
        let close_clicked = response
            .ctx
            .read_response(close_id)
            .is_some_and(|close| close.clicked());
        if !tab.content.is_conversation() && (close_clicked || response.middle_clicked()) {
            self.harness
                .pending_dock_closes
                .push((tab.id, tab.content.clone()));
        }
        if !matches!(tab.content, PaneContent::Terminal) {
            return;
        }
        let lang = self.harness.book.language;
        let scale = self.art.scale;
        let id = tab.id;
        let mut open_settings = false;
        let mut paste = false;
        // egui_xterm owns the terminal-body right-click menu. Attaching this
        // menu to the tab keeps it available without fighting that widget or
        // depending on private crate internals.
        crate::styled_context_menu(response, false, scale, |ui| {
            if ui
                .button(i18n::t(lang, Key::TerminalMenuSettings))
                .clicked()
            {
                open_settings = true;
                ui.close();
            }
            if ui.button(i18n::t(lang, Key::TerminalMenuPaste)).clicked() {
                paste = true;
                ui.close();
            }
        });
        if paste && let Some(session) = self.harness.terminals.get_mut(&id) {
            session.paste(&response.ctx);
        }
        if open_settings {
            self.harness.terminal_settings = Some(id);
            response.ctx.request_repaint();
        }
    }

    fn on_close(&mut self, tab: &mut Pane) -> OnCloseResponse {
        // Context-menu close calls this before egui_dock removes the tab.
        // `paint_panes` releases state after the dock is back so duplicate
        // views keep their buffers, matching `harness_pane` close.
        self.harness
            .pending_dock_closes
            .push((tab.id, tab.content.clone()));
        OnCloseResponse::Close
    }

    fn allowed_in_windows(&self, _tab: &mut Pane) -> bool {
        false
    }

    fn clear_background(&self, _tab: &Pane) -> bool {
        true
    }
}

/// Whether the path has a Markdown extension (case-insensitive).
fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// Reads a workspace file as Markdown. The canonical-path check keeps an edited
/// index entry from escaping the workspace; the size cap keeps the UI responsive.
#[cfg(not(target_arch = "wasm32"))]
fn read_markdown(root: &Path, path: &Path, lang: i18n::Lang) -> Result<String, String> {
    const MAX_MARKDOWN_BYTES: u64 = 512 * 1024;
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(i18n::t(lang, Key::MarkdownReadFailed).into());
    }
    let metadata = std::fs::metadata(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    if !metadata.is_file() {
        return Err(i18n::t(lang, Key::MarkdownReadFailed).into());
    }
    if metadata.len() > MAX_MARKDOWN_BYTES {
        return Err(i18n::t(lang, Key::MarkdownTooLarge).into());
    }
    std::fs::read_to_string(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))
}

#[cfg(target_arch = "wasm32")]
fn read_markdown(_root: &Path, _path: &Path, lang: i18n::Lang) -> Result<String, String> {
    Err(i18n::t(lang, Key::FileTreeUnavailable).into())
}

/// References shared by every level of the recursive tree render.
/// One visible row of the file tree, captured while `egui_ltreeview` draws.
/// `egui_ltreeview` 0.10 does not create AccessKit nodes for rows, so the
/// caller overlays one focusable descriptor per row after the tree returns.
#[derive(Debug)]
struct A11yTreeRow {
    rect: Rect,
    path: String,
    label: String,
    is_dir: bool,
    open: bool,
    depth: usize,
}

/// Semantic activation requested from the accessibility tree for one file row.
#[derive(Debug)]
enum FileRowAction {
    Open(String),
    SetOpen(String, bool),
}

struct TreeCtx<'a, 'art> {
    art: &'a Art<'art>,
    rows: &'a std::cell::RefCell<Vec<(Rect, String)>>,
    a11y_rows: &'a std::cell::RefCell<Vec<A11yTreeRow>>,
    default_open: file_tree::FileTreeDefault,
}

/// Applies an explicit open state to every folder in `node`. `TreeViewState`
/// keeps explicit states separately from `default_open`, so the two toolbar
/// buttons can override the user's per-folder toggles in one pass.
fn set_all_open(
    node: &file_tree::FileNode,
    state: &mut egui_ltreeview::TreeViewState<String>,
    open: bool,
) {
    for child in &node.children {
        if child.is_dir {
            state.set_openness(child.path.clone(), open);
            set_all_open(child, state, open);
        }
    }
}

/// Renders every level of a scanned [`file_tree::FileNode`] tree. Directories
/// are only rendered when open, so a collapsed subtree costs one row.
fn show_file_tree(
    node: &file_tree::FileNode,
    builder: &mut egui_ltreeview::TreeViewBuilder<'_, String>,
    ctx: &TreeCtx<'_, '_>,
    depth: usize,
) {
    let scale = ctx.art.scale;
    for child in &node.children {
        if child.is_dir {
            let label_text = child.name.clone();
            let row_path = child.path.clone();
            let open = builder.node(
                NodeBuilder::dir(child.path.clone())
                    .label_ui(move |ui| {
                        let response = ui.add(
                            egui::Label::new(label_text.clone())
                                .selectable(false)
                                .truncate(),
                        );
                        ctx.a11y_rows.borrow_mut().push(A11yTreeRow {
                            rect: response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            path: row_path.clone(),
                            label: label_text.clone(),
                            is_dir: true,
                            open: false,
                            depth,
                        });
                    })
                    .default_open(ctx.default_open.opens())
                    .icon(move |ui| {
                        ui.add(ctx.art.widget_image("folder", 16. * scale));
                    }),
            );
            if let Some(row) = ctx.a11y_rows.borrow_mut().last_mut()
                && row.path == child.path
            {
                row.open = open;
            }
            if open {
                show_file_tree(child, builder, ctx, depth + 1);
            }
            // `egui_ltreeview` pushes every directory, open or closed, onto its
            // builder stack. Skipping `close_dir` for a collapsed folder would
            // nest all following siblings inside it (and hide them, because the
            // folder is closed), which looked like the root losing its folders.
            builder.close_dir();
        } else {
            let label_text = child.name.clone();
            let row_path = child.path.clone();
            builder.node(
                NodeBuilder::leaf(child.path.clone())
                    .label_ui(move |ui| {
                        let response = ui.add(
                            egui::Label::new(label_text.clone())
                                .selectable(false)
                                .truncate(),
                        );
                        ctx.rows.borrow_mut().push((
                            response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            row_path.clone(),
                        ));
                        ctx.a11y_rows.borrow_mut().push(A11yTreeRow {
                            rect: response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            path: row_path.clone(),
                            label: label_text.clone(),
                            is_dir: false,
                            open: false,
                            depth,
                        });
                    })
                    .icon(move |ui| {
                        ui.add(ctx.art.widget_image("file", 16. * scale));
                    }),
            );
        }
    }
}

/// Exposes the visible `egui_ltreeview` rows as AccessKit tree items and turns
/// semantic activations (Click / Expand / Collapse / Enter / Space) into
/// actions the caller applies to the real tree state.
fn expose_file_tree_rows(
    ui: &mut egui::Ui,
    tree_id: Id,
    rows: &[A11yTreeRow],
    selected: impl Fn(&str) -> bool,
) -> Vec<FileRowAction> {
    let mut actions = Vec::new();
    for row in rows {
        let id = tree_id.with(("a11y-file", row.path.as_str()));
        let response = ui.interact(row.rect, id, egui::Sense::focusable_noninteractive());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &row.label));
        crate::a11y::describe(&response, &row.path);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_level(row.depth);
            node.set_selected(selected(&row.path));
            node.add_action(egui::accesskit::Action::Click);
            if row.is_dir {
                node.set_expanded(row.open);
                node.add_action(egui::accesskit::Action::Expand);
                node.add_action(egui::accesskit::Action::Collapse);
            }
        });
        let (click, expand, collapse, key_activate) = ui.input(|input| {
            (
                input.has_accesskit_action_request(id, egui::accesskit::Action::Click),
                input.has_accesskit_action_request(id, egui::accesskit::Action::Expand),
                input.has_accesskit_action_request(id, egui::accesskit::Action::Collapse),
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space),
            )
        });
        let activate = click || (response.has_focus() && key_activate);
        if row.is_dir {
            let flip = activate || (expand && !row.open) || (collapse && row.open);
            if flip {
                actions.push(FileRowAction::SetOpen(row.path.clone(), !row.open));
            }
        } else if activate {
            actions.push(FileRowAction::Open(row.path.clone()));
        }
    }
    actions
}

/// App palette mapped onto egui_dock's tab bar, separator and body styling.
fn dock_style(ui: &egui::Ui, art: &Art<'_>) -> DockStyle {
    let mut style = DockStyle::from_egui(ui.style().as_ref());
    style.dock_area_padding = Some(egui::Margin::same(0));
    style.main_surface_border_stroke = Stroke::NONE;
    style.separator.width = 6. * art.scale;
    // Keep a pane from being dragged below the same minimum the split check uses.
    style.separator.extra = panes::MIN_PANE * art.scale;
    style.separator.color_idle = art.colors.divider;
    style.separator.color_hovered = art.colors.ink;
    style.separator.color_dragged = art.colors.ink;
    style.tab_bar.height = art.tab_bar_height();
    // A separate overflow scrollbar shifts the pane body down as soon as a
    // title stops fitting. Scrolling over the tab row still reveals hidden tabs.
    style.tab_bar.show_scroll_bar_on_overflow = false;
    // Keep the leftmost tab's rounded stroke off the window edge; the pane body
    // itself stays full-bleed.
    style.tab_bar.inner_margin = egui::Margin::symmetric((4. * art.scale).round() as i8, 0);
    style.tab_bar.bg_fill = art.colors.paper;
    style.tab.tab_body.bg_fill = art.colors.paper;
    style.tab.tab_body.inner_margin = egui::Margin::same(0);
    style.tab.active.bg_fill = art.colors.paper;
    style.tab.hovered.bg_fill = art.colors.sidebar;
    style.tab.inactive.bg_fill = Color32::TRANSPARENT;
    style.tab.active.text_color = art.colors.ink;
    style.tab.hovered.text_color = art.colors.ink;
    style.tab.inactive.text_color = art.colors.muted;
    style.buttons.close_tab_color = art.colors.muted;
    style.buttons.close_tab_active_color = art.colors.ink;
    style.buttons.close_tab_bg_fill = Color32::TRANSPARENT;
    style
}

fn screenshot_label() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "截取应用画布 PNG"
    } else {
        "截取窗口预览"
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn image_link(ui: &mut egui::Ui, kind: ImageKind, path: &std::path::Path) -> Option<String> {
    let prefix = match kind {
        ImageKind::Pair => "对话图已保存：",
        ImageKind::Screenshot => "截图完成，图片路径：",
    };
    let message = format!("{prefix}{}", path.display());
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    let link = ui
        .link(egui::RichText::new(&message).small())
        .on_hover_text(format!("{message}\n在文件管理器中打开所在目录"));
    if link.clicked() {
        return image_output::show_in_file_manager(path)
            .err()
            .map(|error| format!("无法打开文件管理器：{error}"));
    }
    None
}

#[cfg(target_arch = "wasm32")]
fn image_link(
    ui: &mut egui::Ui,
    kind: ImageKind,
    image: &image_output::Artifact,
) -> Option<String> {
    let label = match kind {
        ImageKind::Pair => "下载对话图 PNG",
        ImageKind::Screenshot => "截图完成，下载 PNG",
    };
    if ui.link(egui::RichText::new(label).small()).clicked() {
        return web::download_png(image.filename, &image.bytes)
            .err()
            .map(|error| format!("无法下载 PNG：{error:?}"));
    }
    None
}

fn share_menu(
    response: &egui::Response,
    scope: ShareScope,
    image_available: bool,
    scale: f32,
) -> Option<ShareAction> {
    let image_label = match scope {
        ShareScope::Pair => "生成该对话图",
        ShareScope::Session => screenshot_label(),
    };
    show_menu(response, scale, |ui| {
        let mut action = None;
        if ui.button("复制纯文本").clicked() {
            action = Some(ShareAction::Text);
        }
        if ui.button("复制 Markdown").clicked() {
            action = Some(ShareAction::Markdown);
        }
        if ui
            .add_enabled(image_available, egui::Button::new(image_label))
            .clicked()
        {
            action = Some(ShareAction::Image);
        }
        if action.is_some() {
            ui.close();
        }
        action
    })
    .and_then(|popup| popup.inner)
}

struct WorkspaceRowOutcome {
    clicked: bool,
    swipe_start: Option<Pos2>,
}

fn workspace_session_row(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    session: &sessions::Session,
    conversation: &Conversation,
    active: bool,
    swipe: Option<&ArchiveSwipe>,
    can_start_swipe: bool,
) -> WorkspaceRowOutcome {
    let title = &session.title;
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(33.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let (handle_rect, archive_rect) = archive_slots(art, row);
    let response = ui
        .interact(
            frame,
            ui.scope_id()
                .with(("workspace-session", session.threads[0].id)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::tree_item(
        &response,
        title,
        active,
        if session.node.is_some() { 3 } else { 2 },
        None,
        None,
    );
    let status_tip = session_status::tooltip(conversation.task_status, conversation.llm_connection);
    crate::a11y::describe(&response, &status_tip);
    let clicked = response.clicked();
    let response = response.on_hover_text(status_tip);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    let swipe_start = archive_drag_start(ui, row, can_start_swipe);
    let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let row_frame = frame.translate(shift);
    let hovered = response.hovered() || ui.rect_contains_pointer(row);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    if active {
        painter.rect_filled(row_frame, art.radius(5.), art.colors.paper);
    }
    art.sidebar_row_feedback(
        &painter,
        &response,
        row_frame,
        hovered || response.has_focus(),
        active || swiping,
    );
    if active || hovered || swiping {
        art.paint_icon(&painter, "chevrons-right", handle_rect.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }

    // The task dot stays in the same leading column as Chat rows so status circles
    // line up across groups; the connection icon moves ahead of the archive slots.
    session_status::paint_task(
        &painter,
        art,
        Rect::from_center_size(
            row_frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
            icon_size,
        ),
        conversation.task_status,
    );
    let mut title_frame = frame;
    title_frame.set_right(handle_rect.left());
    if session.worktree.is_some() {
        let badge = Rect::from_center_size(
            Pos2::new(title_frame.right() - icon_size.x / 2., frame.center().y),
            icon_size,
        );
        art.paint_icon(&painter, "git-branch", badge.translate(shift));
        title_frame.set_right(badge.left());
    }
    if let Some(connection) = conversation.llm_connection {
        let connection_rect = Rect::from_center_size(
            title_frame.right_center() - Vec2::new(14. * art.scale, 0.),
            icon_size,
        );
        title_frame.set_right(connection_rect.left());
        session_status::paint_connection(
            &painter,
            art,
            connection_rect.translate(shift),
            connection,
        );
    }
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_frame.translate(shift)),
        ui.make_persistent_id(("workspace-session-title", session.threads[0].id)),
        title_frame.translate(shift),
        title,
        hovered,
        time,
    );
    WorkspaceRowOutcome {
        clicked: clicked && !dragged,
        swipe_start,
    }
}

struct NodeRowOutcome {
    create: bool,
    swipe_start: Option<Pos2>,
}

/// Archive affordances for a node row: the swipe state to render plus whether
/// a new gesture may start.
struct NodeArchive<'a> {
    swipe: Option<&'a ArchiveSwipe>,
    can_start: bool,
}

/// One structural node under a named workspace. Node rows share the session
/// rows' leading column and hover outline, but they are expandable group rows:
/// clicking the title toggles their sessions, the trailing plus creates a
/// session inside the node, and a Git badge marks repository nodes. A right
/// drag starts the same hierarchical archive gesture as workspace rows; child
/// sessions follow the node row's offset and fade.
fn node_row(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    node: &sessions::Node,
    open: &mut bool,
    lang: i18n::Lang,
    create_tip: &str,
    archive: NodeArchive<'_>,
) -> NodeRowOutcome {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(31.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let id = ui.scope_id().with(("sidebar-node", node.id));
    let (handle_rect, archive_rect) = archive_slots(art, row);
    // Keep the create button in the trailing control strip, left of the archive
    // handle so the two affordances never overlap.
    let create_rect = Rect::from_center_size(
        Pos2::new(handle_rect.left() - 14. * art.scale, row.center().y),
        icon_size,
    );
    let mut click_rect = frame;
    click_rect.set_right(create_rect.left());
    let response = ui
        .interact(click_rect, id.with("toggle"), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::disclosure(ui, &response, &node.title, *open);
    crate::a11y::level(&response, 2);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    if (response.clicked() || crate::a11y::disclosure_toggle(ui, &response, *open)) && !dragged {
        *open = !*open;
    }
    let swipe_start = archive_drag_start(ui, row, archive.can_start);
    let (offset, opacity, swiping) = archive.swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let row_frame = frame.translate(shift);
    let hovered = response.hovered() || ui.rect_contains_pointer(row);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    art.sidebar_row_feedback(&painter, &response, row_frame, hovered, swiping);
    if hovered || swiping {
        art.paint_icon(&painter, "chevrons-right", handle_rect.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }
    art.paint_icon(
        &painter,
        if *open {
            "chevron-down"
        } else {
            "sidebar-collapsed-chevron"
        },
        Rect::from_center_size(
            row_frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
            icon_size,
        ),
    );
    let folder = node.folder.trim();
    let mut tip = format!("{}：{}", i18n::t(lang, Key::NodeFolder), folder);
    if node.repo {
        tip.push('\n');
        tip.push_str(i18n::t(lang, Key::NodeRepo));
    }
    let prompt = node.prompt.trim();
    if !prompt.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(prompt);
    }
    crate::a11y::describe(&response, &tip);
    response.on_hover_text(tip);
    let create = ui
        .interact(create_rect, id.with("create"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(create_tip);
    create.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, create.enabled(), create_tip)
    });
    let mut right = create_rect.left() - 2. * art.scale;
    if node.repo {
        let badge = Rect::from_center_size(
            Pos2::new(right - icon_size.x / 2., frame.center().y),
            icon_size,
        );
        art.paint_icon(&painter, "git-branch", badge.translate(shift));
        right = badge.left();
    }
    let title = if folder.is_empty() || folder == "." {
        node.title.clone()
    } else {
        format!("{} · {folder}", node.title)
    };
    let mut title_frame = frame;
    title_frame.set_right(right);
    title_frame = title_frame.translate(shift);
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_frame),
        ui.make_persistent_id(("sidebar-node-title", node.id)),
        title_frame,
        &title,
        hovered,
        time,
    );
    art.icon_feedback(&painter, &create, create_rect.translate(shift));
    art.paint_icon(&painter, "plus-circle", create_rect.translate(shift));
    NodeRowOutcome {
        create: create.clicked() && !dragged,
        swipe_start,
    }
}

struct HeaderArchive<'a> {
    swipe: Option<&'a ArchiveSwipe>,
    can_start: bool,
}

/// Tooltips for the one or two creation buttons after a header title. Named
/// workspaces offer both a session and a node entry; group headers and Chat
/// only offer their own session/workspace entry. `level` is the header's
/// zero-based accessibility depth (group headers sit at 0, named workspaces
/// at 1).
struct HeaderCreate<'a> {
    session: &'a str,
    node: Option<&'a str>,
    level: usize,
}

struct HeaderAction {
    create: bool,
    create_node: bool,
    swipe_start: Option<Pos2>,
}

fn sidebar_header(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    name: &str,
    open: &mut bool,
    sort: Option<(&mut Sort, &str)>,
    tips: HeaderCreate<'_>,
    archive: Option<HeaderArchive<'_>>,
) -> HeaderAction {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(29.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let slots = archive.as_ref().map(|_| archive_slots(art, row));
    let sort_rect = sort.as_ref().map(|_| {
        Rect::from_center_size(
            row.right_center() - Vec2::new(20. * art.scale, 0.),
            icon_size,
        )
    });
    let galley = ui.painter().layout_no_wrap(
        name.to_owned(),
        FontId::proportional(18. * art.font_scale),
        art.colors.ink,
    );
    let title_x = frame.left() + 34. * art.scale;
    let mut action_right = row.right() - 5. * art.scale;
    if let Some((handle, _)) = slots {
        action_right = handle.left() - 4. * art.scale;
    }
    if let Some(rect) = sort_rect {
        action_right = action_right.min(rect.left() - 4. * art.scale);
    }
    let node_rect = tips.node.map(|_| {
        Rect::from_min_size(
            Pos2::new(
                action_right - icon_size.x,
                row.center().y - icon_size.y / 2.,
            ),
            icon_size,
        )
    });
    let create_right = node_rect.map_or(action_right, |rect| rect.left() - 2. * art.scale);
    let create_left = (title_x + galley.size().x + 6. * art.scale).min(create_right - icon_size.x);
    let create_rect = Rect::from_min_size(
        Pos2::new(create_left, row.center().y - icon_size.y / 2.),
        icon_size,
    );
    let mut title_rect = row;
    title_rect.set_right(create_rect.left());
    let id = ui.scope_id().with(("sidebar-section", name));
    let toggle = ui
        .interact(title_rect, id.with("toggle"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::disclosure(ui, &toggle, name, *open);
    crate::a11y::level(&toggle, tips.level);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    let swipe_start = archive
        .as_ref()
        .and_then(|archive| archive_drag_start(ui, row, archive.can_start));
    if (toggle.clicked() || crate::a11y::disclosure_toggle(ui, &toggle, *open)) && !dragged {
        *open = !*open;
    }
    let create = ui
        .interact(create_rect, id.with("create"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tips.session);
    create.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, create.enabled(), tips.session)
    });
    let node_create = tips.node.map(|tip| {
        let response = ui
            .interact(
                node_rect.unwrap_or(create_rect),
                id.with("create-node"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip));
        response
    });
    let sort_button = if let (Some((sort, time)), Some(rect)) = (sort, sort_rect) {
        let response = ui
            .interact(rect, id.with("sort"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("排序");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "排序"));
        show_menu(&response, art.scale, |ui| {
            for (value, name) in [
                (Sort::Time, time),
                (Sort::Status, "状态"),
                (Sort::Language, "语言"),
            ] {
                if ui.selectable_value(sort, value, name).clicked() {
                    ui.close();
                }
            }
        });
        Some((rect, response))
    } else {
        None
    };
    let swipe = archive.as_ref().and_then(|archive| archive.swipe);
    let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    let hovered = ui.ctx().pointer_hover_pos().is_some() && ui.rect_contains_pointer(row);
    art.sidebar_row_feedback(
        &painter,
        &toggle,
        frame.translate(shift),
        hovered || toggle.has_focus(),
        swiping,
    );
    let icon = if *open {
        "chevron-down"
    } else {
        "sidebar-collapsed-chevron"
    };
    let leading_center =
        frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.) + shift;
    art.paint_icon(
        &painter,
        icon,
        Rect::from_center_size(leading_center, icon_size),
    );
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_rect.translate(shift)),
        ui.make_persistent_id(("sidebar-header-title", name)),
        frame.translate(shift),
        name,
        hovered,
        time,
    );
    art.icon_feedback(&painter, &create, create_rect.translate(shift));
    art.paint_icon(&painter, "plus-circle", create_rect.translate(shift));
    if let (Some(rect), Some(response)) = (node_rect, &node_create) {
        art.icon_feedback(&painter, response, rect.translate(shift));
        art.paint_icon(&painter, "plus-circle", rect.translate(shift));
    }
    if let Some((rect, response)) = sort_button {
        art.icon_feedback(&painter, &response, rect.translate(shift));
        art.paint_icon(&painter, "sort", rect.translate(shift));
    }
    if let Some((handle, archive_rect)) = slots
        && (hovered || swiping)
    {
        art.paint_icon(&painter, "chevrons-right", handle.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }
    HeaderAction {
        create: create.clicked() && !dragged,
        create_node: node_create.is_some_and(|response| response.clicked() && !dragged),
        swipe_start,
    }
}

/// Window-derived layout scale shared by the frame loop and config hot reload,
/// so a theme applied from TOML re-themes diagrams at the same size.
fn layout_scale(ctx: &egui::Context) -> f32 {
    (ctx.viewport_rect().width() / 950.).clamp(0.68, 1.)
}

fn load_art(ctx: &egui::Context, dark: bool) -> HashMap<&'static str, egui::TextureHandle> {
    let pixels = image::load_from_memory_with_format(
        include_bytes!("../assets/avatar.png"),
        image::ImageFormat::Png,
    )
    .expect("valid embedded avatar PNG")
    .into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw());
    let avatar = ctx.load_texture("avatar", image, egui::TextureOptions::LINEAR);
    std::iter::once(("avatar", avatar))
        .chain(icons::controls(ctx, Palette::new(dark).ink))
        .chain(conversation::jump_icons(ctx, dark))
        .collect()
}

impl eframe::App for Harness {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        #[cfg(not(target_arch = "wasm32"))]
        self.window_controls.reconcile_input(raw);
        self.capture_terminal_context_click(raw);
    }

    #[cfg(all(test, target_arch = "wasm32"))]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        // The window clear color follows the theme's paper so rounded corners and
        // the borderless frame never flash a different neutral.
        let paper = self.palette().paper;
        [
            paper.r() as f32 / 255.,
            paper.g() as f32 / 255.,
            paper.b() as f32 / 255.,
            1.,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.poll_image_job();
        let ctx = ui.ctx().clone();
        let bounds = ctx.viewport_rect();
        let scale = layout_scale(&ctx);
        self.update_pane_resizing(&ctx, scale);
        self.tree_context_click = if ctx.input(|input| input.pointer.secondary_clicked()) {
            ctx.input(|input| input.pointer.interact_pos())
        } else {
            None
        };
        clipboard::drain(&ctx);
        self.poll_attachment_pick();
        self.poll_sessions(&ctx);
        self.poll_pane_control();
        self.poll_voice(&ctx);
        self.math.pump(&ctx);
        self.mermaid.pump(&ctx);
        self.favicons.pump(&ctx);
        let shortcuts = self.keymap.resolve(&ctx);
        self.handle_shortcuts(shortcuts, &ctx);
        if self.textures.is_empty() {
            self.textures = load_art(&ctx, self.effective_dark());
        }
        let size = bounds.size() / scale;
        let origin = bounds.min;
        let previous = self.effective_dark();
        let textures = std::mem::take(&mut self.textures);
        let art = Art {
            origin,
            scale,
            font_scale: self.font_scale(),
            colors: self.palette(),
            textures: &textures,
        };
        ui.painter().rect_filled(bounds, 0, art.colors.paper);
        self.warm_math(&ctx, &art);
        self.favicons.begin_frame(
            !self.controls.show_more
                && self.controls.dialog.is_none()
                && self.terminal_settings.is_none()
                && !egui::Popup::is_any_open(&ctx)
                && self.toasts.is_empty(),
        );
        if self.controls.show_more {
            self.more_screen(ui, &art, bounds);
        } else {
            self.show_workspace(ui, &art, bounds, size);
        }
        // The dock is hidden while 「更多」 is open, so a deferred layout write
        // from a separator drag must be flushed here rather than in paint_panes.
        self.flush_layout(&ctx);
        // eframe's web backend does not implement AccessKit; mirror the dock
        // into a hidden ARIA tree so the browser can expose the panes/tabs.
        #[cfg(target_arch = "wasm32")]
        crate::a11y_web::sync(self, !self.controls.show_more);
        self.session_dialog(ui, &art);

        paint_header_marks(&ctx, &art);
        self.terminal_settings_modal(ui, &art);
        #[cfg(not(target_arch = "wasm32"))]
        self.window_controls.show(&ctx, &art);
        #[cfg(not(target_arch = "wasm32"))]
        resize_window(ui, bounds);
        if self.math.has_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        if self.math_warmup.enabled && self.math_warmup.phase != WarmupPhase::Done {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.flush_status(&ctx);
        self.toast_textures.show(&ctx, &mut self.toasts);
        self.favicons.flush_overlays(&ctx);
        self.textures = if previous != self.effective_dark() {
            ctx.set_theme(if self.effective_dark() {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            load_art(&ctx, self.effective_dark())
        } else {
            textures
        };
    }
}

impl Harness {
    fn show_workspace(&mut self, ui: &mut egui::Ui, art: &Art<'_>, bounds: Rect, size: Vec2) {
        let ctx = ui.ctx().clone();
        let scale = art.scale;
        self.advance_archive(&ctx, scale);
        let sidebar_id = Id::unique("sidebar-overlay");
        let sidebar_rect = art.rect([0., 0., SIDEBAR_WIDTH, size.y]);
        let tracking_rect = if self.sidebar_hovered || self.sidebar_pinned {
            sidebar_rect
        } else {
            art.rect([
                0.,
                0.,
                SIDEBAR_WIDTH * self.sidebar_motion.progress(),
                size.y,
            ])
        };
        let (now, pointer) = ctx.input(|input| (input.time, input.pointer.hover_pos()));
        #[cfg(target_arch = "wasm32")]
        let pointer = if self.web_sidebar_dismissed {
            // Clicking the Web toggle to close must win over hovering the same area.
            self.web_sidebar_dismissed = self.sidebar_motion.progress() > 0.
                && pointer.is_some_and(|pos| sidebar_rect.contains(pos));
            pointer.filter(|_| !self.web_sidebar_dismissed)
        } else {
            pointer
        };
        let held_open = self.sidebar_pinned
            || (self.sidebar_motion.progress() > 0. && egui::Popup::is_any_open(&ctx))
            || self.archive_swipe.is_some();
        self.sidebar_hovered = sidebar_hover_target(bounds, tracking_rect, pointer);
        if let Some(delay) = self
            .sidebar_motion
            .update(now, self.sidebar_hovered, held_open)
        {
            ctx.request_repaint_after(delay);
        }
        let slide = self.sidebar_motion.progress();
        let layout = WindowLayout::new(size, slide, 0.);
        let pane_bounds = Rect::from_min_max(art.at(layout.left, HEADER), art.at(size.x, size.y));
        if slide == 0. {
            paint_edge_gradient(
                ui.painter(),
                sidebar_trigger_rect(bounds),
                Color32::from_rgba_unmultiplied(90, 190, 250, 160),
            );
            // The native sidebar normally opens on hover. Screen-reader users
            // and external agents cannot hover, so expose the same strip as a
            // focusable, invisible button; activating it pins the sidebar open.
            let trigger = ui.interact(
                sidebar_trigger_rect(bounds),
                Id::unique("sidebar-open-a11y"),
                Sense::click(),
            );
            let lang = self.book.language;
            trigger.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    i18n::t(lang, Key::A11yShowSidebar),
                )
            });
            crate::a11y::describe(
                &trigger,
                &format!("Ctrl+B · {}", i18n::t(lang, Key::ShortcutToggleSidebar)),
            );
            if trigger.clicked() {
                self.sidebar_pinned = true;
                self.sidebar_hovered = true;
                ui.ctx().request_repaint();
            }
        }

        self.paint_panes(ui, art, pane_bounds);
        // Draw the floating actions in the foreground layer: the dock owns the
        // pane hit-test, and a same-layer overlay could lose a click that lands
        // on the boundary between the toolbar and the top-right pane. Position
        // the Area exactly over the toolbar so `layer_id_at` (which egui_dock
        // consults before focusing a pane) reports this foreground layer there.
        let toolbar = art.rect(split_toolbar_bounds(size));
        egui::Area::new(egui::Id::unique("main-view-actions"))
            .order(egui::Order::Foreground)
            .fixed_pos(toolbar.min)
            .show(&ctx, |ui| self.main_view_actions(ui, art, size));
        // Measure the area on its first frame even when closed, then keep its layout fixed
        // while the layer transform slides both its paint and hit targets together.
        if slide > 0. || egui::AreaState::load(&ctx, sidebar_id).is_none() {
            let order = egui::Order::Middle;
            let translation = Vec2::new((layout.left - SIDEBAR_WIDTH) * scale, 0.);
            ctx.set_transform_layer(
                egui::LayerId::new(order, sidebar_id),
                egui::emath::TSTransform::from_translation(translation),
            );
            egui::Area::new(sidebar_id)
                .order(order)
                .fixed_pos(sidebar_rect.min)
                .default_size(sidebar_rect.size())
                .constrain(false)
                .interactable(slide > 0.)
                .fade_in(false)
                .show(&ctx, |ui| {
                    ui.set_min_size(sidebar_rect.size());
                    ui.set_clip_rect(bounds.translate(-translation));
                    let opacity = 1. - (1. - slide).powi(2);
                    paint_edge_gradient(
                        ui.painter(),
                        art.rect([SIDEBAR_WIDTH, 0., SIDEBAR_SHADOW, size.y]),
                        Color32::from_black_alpha((90. * opacity).round() as u8),
                    );
                    ui.shrink_clip_rect(sidebar_rect);
                    ui.multiply_opacity(opacity);
                    art.round(ui, [0., 0., SIDEBAR_WIDTH, size.y], 0., art.colors.sidebar);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar_rect), |ui| {
                        self.sidebar(ui, art)
                    });
                });
        }
        #[cfg(target_arch = "wasm32")]
        egui::Area::new(Id::unique("web-sidebar-control"))
            .order(egui::Order::Foreground)
            .fixed_pos(art.at(12., 14.))
            .fade_in(false)
            .show(&ctx, |ui| {
                let sidebar =
                    art.flow_button(ui, "web-sidebar", "columns", 24., "展开或收起侧边栏");
                crate::a11y::toggle(&sidebar, "展开或收起侧边栏", self.sidebar_pinned);
                if sidebar.clicked() {
                    self.sidebar_pinned = !self.sidebar_pinned;
                    self.web_sidebar_dismissed = !self.sidebar_pinned;
                    if self.web_sidebar_dismissed {
                        self.sidebar_hovered = false;
                    }
                    ctx.request_repaint();
                }
            });
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn popup_lists_reuse_the_app_stroke_and_have_no_default_fill() {
        for dark in [false, true] {
            let visuals = app_visuals(dark);
            let colors = Palette::new(dark);
            assert_eq!(visuals.window_stroke, Stroke::new(2., colors.ink));
            assert_eq!(visuals.window_fill, colors.paper);
            assert_eq!(visuals.menu_corner_radius, egui::CornerRadius::same(5));
            assert_eq!(
                visuals.widgets.hovered.bg_stroke.width,
                visuals.window_stroke.width
            );
            assert_eq!(visuals.widgets.hovered.weak_bg_fill, Color32::TRANSPARENT);
            assert_eq!(visuals.widgets.active.weak_bg_fill, Color32::TRANSPARENT);
            let ctx = egui::Context::default();
            ctx.set_visuals_of(egui::Theme::Light, app_visuals(false));
            ctx.set_visuals_of(egui::Theme::Dark, app_visuals(true));
            ctx.set_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            assert_eq!(ctx.global_style().visuals.window_fill, colors.paper);
            assert_eq!(ctx.global_style().visuals.dark_mode, dark);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn menu_row_hover_draws_the_shared_outline() {
        let ctx = egui::Context::default();
        ctx.set_visuals_of(egui::Theme::Light, app_visuals(false));
        ctx.set_theme(egui::Theme::Light);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400., 300.));
        let trigger = std::cell::Cell::new(Rect::NOTHING);
        let row = std::cell::Cell::new(Rect::NOTHING);
        let render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("More");
                    trigger.set(response.rect);
                    show_menu(&response, 1., |ui| {
                        row.set(ui.button("恢复已归档对话").rect);
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        render(vec![]);
        let origin = trigger.get().center();
        let button = |pressed| egui::Event::PointerButton {
            pos: origin,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(origin), button(true)]);
        render(vec![button(false)]);
        assert!(row.get().is_positive(), "menu row did not open");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn enter_sends_while_shift_enter_does_not() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 220.));
        let key = |shift| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        };
        let run = |harness: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let height = ui.available_height();
                    harness.composer(ui, &art, height)
                },
            );
            out.textures_delta.clear();
        };
        harness.draft = "hi".into();
        harness.draft_focused = true;
        run(&mut harness, vec![key(false)]);
        assert!(harness.draft.is_empty(), "plain Enter sends the draft");
        assert!(
            !harness.controls.pending.is_empty(),
            "Enter started a request"
        );
        harness.draft = "a".into();
        harness.draft_focused = true;
        run(&mut harness, vec![key(true)]);
        assert_eq!(harness.draft, "a", "Shift+Enter must not send");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn enter_sends_text_inserted_in_the_same_frame() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 640.));
        let run = |harness: &mut Harness, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let height = ui.available_height();
                    harness.composer(ui, &art, height)
                },
            );
            out.textures_delta.clear();
        };
        harness.focus_composer = true;
        run(&mut harness, vec![]);
        assert!(harness.draft_focused, "the draft input takes focus");
        run(
            &mut harness,
            vec![
                egui::Event::Text("读取附件".into()),
                egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert!(harness.draft.is_empty(), "the whole batch is sent");
        let pending = harness
            .controls
            .pending
            .values()
            .next()
            .expect("Enter started a request");
        assert_eq!(pending.question, "读取附件");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sending_shows_own_message_and_spinner_at_the_bottom_immediately() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 640.);
        harness.draft = "你好，立即显示".into();
        harness.send_draft(&ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| harness.chat(ui, &art, WindowLayout::new(size, 0., 0.)),
        );
        output.textures_delta.clear();
        let texts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.visual_bounding_rect().top(),
                )),
                _ => None,
            })
            .collect();
        assert!(
            !texts.iter().any(|(t, _)| t.contains("等待回复")),
            "waiting must be an icon, not a top banner"
        );
        let own = texts
            .iter()
            .find(|(t, _)| t == "你好，立即显示")
            .expect("own message renders immediately");
        let last_pair_top = texts
            .iter()
            .filter(|(t, _)| t != "你好，立即显示" && t != "Edit message" && t != "停止接收")
            .map(|(_, y)| *y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(own.1 > last_pair_top, "own message sits below the history");
        assert!(
            output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures["loader-circle"].id())),
            "waiting spinner is painted"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn attachments_belong_to_their_thread_and_leave_the_composer_on_send() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.selected = 0;
        let first = harness.book.sessions[0].thread().id;
        let second = harness.book.sessions[1].thread().id;
        let attachment = attachments::Attachment::text("note.txt", 5, "hello", false);
        harness
            .controls
            .attachments
            .insert(first, vec![attachment.clone()]);
        harness.apply_attachment_pick(
            second,
            Ok(attachments::LoadOutcome {
                attachments: vec![attachment],
                errors: Vec::new(),
            }),
        );
        assert_eq!(harness.draft_attachment_count(), 1);
        harness.draft = "看看这个".into();
        harness.send_draft(&ctx);
        assert!(!harness.controls.attachments.contains_key(&first));
        let pending = harness
            .controls
            .pending
            .get(&first)
            .expect("request started");
        assert_eq!(pending.question, "看看这个");
        assert_eq!(pending.attachments, vec!["note.txt".to_owned()]);
        assert!(
            harness.controls.attachments.contains_key(&second),
            "another thread keeps its own attachment draft"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn composer_natural_height_grows_for_attachment_chips() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.selected = 0;
        let thread = harness.book.sessions[0].thread().id;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let measure = |harness: &Harness| {
            let mut height = 0.;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 640.))),
                    ..Default::default()
                },
                |ui| height = harness.composer_natural_height(ui, &art),
            );
            output.textures_delta.clear();
            height
        };
        let without = measure(&harness);
        harness.controls.attachments.insert(
            thread,
            vec![attachments::Attachment::text("note.txt", 5, "hello", false)],
        );
        let with = measure(&harness);
        assert!(
            with > without,
            "{with} must reserve the chip row over {without}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn composer_draws_attachment_chips_and_removes_them() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.selected = 0;
        let thread = harness.book.sessions[0].thread().id;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        harness.controls.attachments.insert(
            thread,
            vec![attachments::Attachment::text("note.txt", 5, "hello", false)],
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 640.))),
                ..Default::default()
            },
            |ui| {
                let height = ui.available_height();
                harness.composer(ui, &art, height);
            },
        );
        output.textures_delta.clear();
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|text| text.contains("note.txt")),
            "attachment chip must be visible: {texts:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn messages_sent_during_a_reply_wait_in_the_branch_queue() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 640.);
        harness.draft = "first".into();
        harness.send_draft(&ctx);
        let thread = harness.book.sessions[harness.selected].thread().id;
        assert!(harness.controls.jobs.is_active(thread));

        // A second send while the reply streams becomes a queue row, not an error.
        harness.draft = "second".into();
        harness.send_draft(&ctx);
        assert!(harness.draft.is_empty());
        assert_eq!(harness.controls.queues[&thread].len(), 1);
        assert_eq!(harness.controls.pending[&thread].question, "first");
        assert!(harness.queue_height(&art, size.y) > 0.);

        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| harness.chat(ui, &art, WindowLayout::new(size, 0., 0.)),
        );
        output.textures_delta.clear();
        let painted = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            painted.contains("排队消息"),
            "queue header is painted: {painted:?}"
        );

        // The queued row is sent only after the running reply has been stored.
        // One frame starts the demo, one streams its text, one finishes and
        // dispatches the next row.
        for _ in 0..3 {
            harness.poll_sessions(&ctx);
        }
        assert_eq!(harness.controls.pending[&thread].question, "second");
        assert!(harness.controls.queues[&thread].is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn send_now_stores_the_visible_part_of_the_reply_first() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.draft = "first".into();
        harness.send_draft(&ctx);
        let thread = harness.book.sessions[harness.selected].thread().id;
        harness.poll_sessions(&ctx);
        harness
            .controls
            .pending
            .get_mut(&thread)
            .expect("the first request is pending")
            .progress = "已经写了一半".into();
        for text in ["second", "third"] {
            harness.draft = text.into();
            harness.send_draft(&ctx);
        }
        let row = harness.controls.queues[&thread]
            .messages()
            .front()
            .unwrap()
            .id;
        harness.apply_queue_action(thread, crate::queue_ui::Action::SendNow(row), &ctx);

        // The interrupted turn is history with the text the user already saw.
        let pair = harness
            .store
            .page(thread, 2, 1)
            .expect("transcript is readable")
            .pop()
            .expect("the interrupted turn was stored");
        assert_eq!(pair.answer, "已经写了一半");
        assert!(
            pair.notices.iter().any(|notice| {
                notice.kind == crate::attachment_flow::NoticeKind::ReplyInterrupted
            })
        );
        assert_eq!(
            harness.conversations[harness.selected].task_status,
            TaskStatus::Queued
        );

        // The chosen row is now in flight and the rest stays queued in order.
        assert_eq!(harness.controls.pending[&thread].question, "second");
        assert_eq!(harness.controls.queues[&thread].len(), 1);
        assert_eq!(
            harness.controls.queues[&thread]
                .messages()
                .front()
                .unwrap()
                .text,
            "third"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_failed_queued_send_restores_the_row_and_pauses_dispatch() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let thread = harness.book.sessions[harness.selected].thread().id;
        let index = harness.selected;
        // A remote model without a matching provider fails before any request.
        harness.book.sessions[index].config.model =
            crate::provider::ModelKey::new("missing-provider", "model");
        assert!(
            harness
                .controls
                .queues
                .entry(thread)
                .or_default()
                .push("queued".into(), vec![])
                .is_ok()
        );
        harness.poll_sessions(&ctx);
        let queue = &harness.controls.queues[&thread];
        assert_eq!(queue.len(), 1, "the row is kept at its position");
        assert!(queue.paused, "a failed dispatch must not loop");
        assert!(!harness.controls.pending.contains_key(&thread));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn deleting_a_session_drops_its_outbox() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let index = 1;
        let thread = app.book.sessions[index].thread().id;
        assert!(
            app.controls
                .queues
                .entry(thread)
                .or_default()
                .push("queued".into(), vec![])
                .is_ok()
        );
        let old_active = app.book.sessions[app.selected].thread().id;
        let deletion = app.book.delete_session(index, &mut *app.store).unwrap();
        app.apply_deletion(&deletion, old_active);
        assert!(!app.controls.queues.contains_key(&thread));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn streaming_reply_rerenders_with_each_token_batch() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 640.);
        harness.draft = "写一段代码".into();
        harness.send_draft(&ctx);
        let thread = *harness
            .controls
            .pending
            .keys()
            .next()
            .expect("request is pending");
        let render = |harness: &mut Harness| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| harness.chat(ui, &art, WindowLayout::new(size, 0., 0.)),
            );
            output.textures_delta.clear();
            output
        };
        let visible = |output: &egui::FullOutput| -> String {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        // A batch that ends inside a code fence: prose renders, the fence is a placeholder.
        harness
            .controls
            .pending
            .get_mut(&thread)
            .expect("request is pending")
            .progress = "Here is the code:\n\n```rust\nfn main(\n".into();
        let open = render(&mut harness);
        let text = visible(&open);
        assert!(text.contains("Here is the code"), "{text:?}");
        assert!(
            !text.contains("main(") && !text.contains("```"),
            "an open fence must stay hidden: {text:?}"
        );
        assert!(text.contains("正在生成代码块"), "{text:?}");

        // The closing fence arrives: the block replaces the placeholder in place.
        harness
            .controls
            .pending
            .get_mut(&thread)
            .expect("request is still pending")
            .progress = "Here is the code:\n\n```rust\nfn main() {}\n```\n".into();
        let closed = render(&mut harness);
        let text = visible(&closed);
        assert!(text.contains("main"), "the code block renders: {text:?}");
        assert!(!text.contains("```"), "{text:?}");
        assert!(!text.contains("正在生成代码块"), "{text:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn composer_rails_flex_wrap_into_columns_when_short() {
        // Full height: six buttons fit on the vertical main axis.
        assert_eq!(flex_rows(159., 24., 3.), 6);
        assert_eq!(flex_columns(6, 6), 1);
        // Compressed: four rows, so six buttons wrap into two columns.
        assert_eq!(flex_rows(111., 24., 3.), 4);
        assert_eq!(flex_columns(6, 4), 2);
        assert_eq!(flex_columns(7, 3), 3);
        assert_eq!(flex_rail_width(2, 24., 8.), 56.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn short_chat_pane_clips_the_transcript_above_the_composer() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 340.);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| harness.chat(ui, &art, WindowLayout::new(size, 0., 0.)),
        );
        output.textures_delta.clear();
        let placeholder = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Edit message" => {
                    Some(text.visual_bounding_rect().top())
                }
                _ => None,
            })
            .expect("composer placeholder");
        let answer = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("你看到的") => {
                    Some(shape.clip_rect)
                }
                _ => None,
            })
            .expect("demo answer painted");
        assert!(
            answer.bottom() <= placeholder,
            "transcript must stop above the composer: {answer:?} vs placeholder {placeholder}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn click_cursor_respects_the_theme_and_specialized_widgets() {
        use egui::CursorIcon;

        for dark in [false, true] {
            let ctx = egui::Context::default();
            ctx.set_visuals(app_visuals(dark));
            let textures = load_art(&ctx, dark);
            let art = Art {
                origin: Pos2::ZERO,
                scale: 1.,
                font_scale: 1.,
                colors: Palette::new(dark),
                textures: &textures,
            };
            let mut draft = String::new();
            let mut render = |hover: Option<Pos2>| {
                let mut positions = None;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events: hover.into_iter().map(egui::Event::PointerMoved).collect(),
                        ..Default::default()
                    },
                    |ui| {
                        let icon = art
                            .flow_button(ui, "click", "share", 24., "Share")
                            .rect
                            .center();
                        let button = ui.button("Copy").rect.center();
                        let disabled = ui
                            .add_enabled(false, egui::Button::new("Disabled"))
                            .rect
                            .center();
                        let link = ui.link("Download").rect.center();
                        let drag = ui
                            .allocate_response(Vec2::splat(24.), Sense::drag())
                            .on_hover_cursor(CursorIcon::Grab)
                            .rect
                            .center();
                        let edit = ui.text_edit_singleline(&mut draft).rect.center();
                        positions = Some((icon, button, disabled, link, drag, edit));
                    },
                );
                output.textures_delta.clear();
                (positions.unwrap(), output.platform_output.cursor_icon)
            };
            let ((icon, button, disabled, link, drag, edit), _) = render(None::<Pos2>);
            for (pos, expected) in [
                (icon, CursorIcon::PointingHand),
                (button, CursorIcon::PointingHand),
                (disabled, CursorIcon::Default),
                (link, CursorIcon::PointingHand),
                (drag, CursorIcon::Grab),
                (edit, CursorIcon::Text),
            ] {
                assert_eq!(render(Some(pos)).1, expected);
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn splitting_in_four_directions_adds_focused_panes() {
        let mut panes = panes::PaneTree::conversation();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        for direction in [
            Direction::Right,
            Direction::Down,
            Direction::Left,
            Direction::Up,
        ] {
            panes.record_focus(bounds, Pos2::ZERO, 1.);
            let before = panes.tab_count();
            assert!(panes.split_focused(direction, PaneContent::Diff, bounds));
            assert_eq!(panes.tab_count(), before + 1);
        }
        // A focused pane too small to keep two minimums refuses the split.
        let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(200., 200.));
        panes.record_focus(tiny, Pos2::ZERO, 1.);
        assert!(!panes.split_focused(Direction::Right, PaneContent::Diff, bounds));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn icon_hover_draws_an_immediate_outline_and_fades_in_relief_without_fill() {
        let ctx = egui::Context::default();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let button = [20., 20., 24., 24.];
        let rect = art.rect(button);
        let render = |time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    art.button(ui, "test", "mic", button, "Voice");
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Rect(shape) if shape.rect.intersects(rect) => Some(shape),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(render(0., vec![]).is_empty());
        let first = render(0.05, vec![egui::Event::PointerMoved(rect.center())]);
        let final_frame = render(0.3, vec![]);
        for shapes in [&first, &final_frame] {
            assert!(
                shapes
                    .iter()
                    .all(|shape| shape.fill == Color32::TRANSPARENT)
            );
            assert!(shapes.iter().any(|shape| shape.rect == rect
                && shape.blur_width == 0.
                && shape.stroke.color == art.colors.ink
                && shape.corner_radius.nw > 0));
        }
        let alpha = |shapes: &[egui::epaint::RectShape]| -> u16 {
            shapes
                .iter()
                .filter(|shape| shape.blur_width > 0.)
                .map(|shape| u16::from(shape.stroke.color.a()))
                .sum()
        };
        assert_eq!(
            final_frame
                .iter()
                .filter(|shape| shape.blur_width > 0.)
                .count(),
            2
        );
        assert!(alpha(&first) < alpha(&final_frame));
        let exited = render(0.4, vec![egui::Event::PointerMoved(Pos2::ZERO)]);
        assert!(exited.iter().all(|shape| shape.blur_width > 0.));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_lock_shows_the_current_pin_state() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        for (pinned, expected, unexpected) in [
            (false, "unlock-alt", "unlock"),
            (true, "unlock", "unlock-alt"),
        ] {
            harness.sidebar_pinned = pinned;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.horizontal(|ui| harness.profile_controls(ui, &art));
            });
            output.textures_delta.clear();
            let shows = |name| {
                output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id()))
            };
            assert!(shows(expected) && !shows(unexpected));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_footer_keeps_profile_controls_inside_narrow_sidebar() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        // Match the layout scale of a 560-pixel-wide window: the sidebar is
        // narrower here while the 36-point profile name keeps its font size.
        let scale = 0.68;
        let art = Art {
            origin: Pos2::ZERO,
            scale,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH * scale, 380.));
        let body = Rect::from_min_max(
            sidebar.min + Vec2::new(6., 0.),
            sidebar.max - Vec2::new(6., 0.),
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(sidebar),
                ..Default::default()
            },
            |ui| {
                ui.set_clip_rect(sidebar);
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    ui.set_min_size(body.size());
                    harness.sidebar_footer(ui, &art);
                });
            },
        );
        output.textures_delta.clear();
        let image_rect = |name: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                    let mut rect = Rect::NOTHING;
                    for vertex in &mesh.vertices {
                        rect.extend_with(vertex.pos);
                    }
                    Some(rect)
                }
                _ => None,
            })
        };
        let lock = image_rect("unlock-alt").expect("footer draws the lock control");
        assert!(
            lock.max.x <= body.right() + 0.5,
            "lock {lock:?} escapes {body:?}"
        );
        let mut leftmost_control = f32::INFINITY;
        for name in ["more-horizontal", "sun", "sun-alt", "unlock", "unlock-alt"] {
            if let Some(rect) = image_rect(name) {
                assert!(
                    rect.max.x <= body.right() + 0.5,
                    "{name} {rect:?} escapes {body:?}"
                );
                leftmost_control = leftmost_control.min(rect.left());
            }
        }
        assert!(leftmost_control.is_finite(), "footer draws its controls");
        let label = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "User" => Some(text),
                _ => None,
            })
            .expect("footer draws the profile name");
        assert_eq!(label.galley.job.halign, egui::Align::Min);
        assert!(
            label.pos.x >= body.left() + 46. * scale,
            "name starts at {} before the avatar slot",
            label.pos.x
        );
        assert!(
            label.pos.x + label.galley.size().x <= leftmost_control - 4.,
            "name ends at {} but controls start at {leftmost_control}",
            label.pos.x + label.galley.size().x
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_reserves_space_throughout_the_slide() {
        let size = Vec2::new(950., 640.);
        let collapsed = WindowLayout::new(size, 0., 300.);
        let halfway = WindowLayout::new(size, 0.5, 300.);
        let expanded = WindowLayout::new(size, 1., 300.);
        assert_eq!(halfway.left, SIDEBAR_WIDTH / 2.);
        assert!(collapsed.chat_width() > halfway.chat_width());
        assert!(halfway.chat_width() > expanded.chat_width());
        assert_eq!(WindowLayout::new(size, 1., 0.).chat_right, size.x);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dock_panes_share_the_paper_background_and_clip_their_content() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        // Diff is a repository-node view; select a repo session so the pane
        // paints its real placeholder while this test checks dock layout.
        let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = repo;
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let render = |harness: &mut Harness| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        // Warm-up frame resolves the dock's stored leaf rects.
        render(&mut harness);
        harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Diff, bounds)
        );
        let output = render(&mut harness);
        let glow = Color32::from_rgba_unmultiplied(154, 205, 50, 96);
        assert!(
            output
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
            if mesh.vertices.iter().any(|vertex| vertex.color == glow))),
            "the focused pane should keep its inward focus rim"
        );
        // The diff pane paints the app's paper background, not the sidebar gray.
        assert!(
            output
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Rect(fill)
            if fill.fill == art.colors.paper && fill.rect.width() < bounds.width()))
        );
        // Pane content is clipped to its own tab body so it cannot bleed into a neighbour.
        let diff_text = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "diff" => Some(shape.clip_rect),
                _ => None,
            })
            .expect("diff label painted");
        assert!(diff_text.width() < bounds.width());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn diff_pane_hides_git_content_after_switching_to_chat() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = repo;
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let render = |harness: &mut Harness| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        render(&mut harness);
        harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Diff, bounds)
        );
        let text = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(text(&render(&mut harness)).contains("diff"));
        // Switching to Chat keeps the tab but replaces Git content with a notice.
        harness.selected = 0;
        let chat = text(&render(&mut harness));
        assert!(chat.contains("Diff 视图仅用于 Git 仓库节点"), "{chat}");
        assert!(!chat.lines().any(|line| line == "diff"), "{chat}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hovering_a_dock_separator_shows_the_os_resize_cursor() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        render(&mut harness, vec![]);
        harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Diff, bounds)
        );
        // A layout pass records the leaf viewports the cursor helper reads.
        render(&mut harness, vec![]);
        let output = render(
            &mut harness,
            vec![egui::Event::PointerMoved(Pos2::new(450., 300.))],
        );
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::ResizeColumn
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_dock_separator_drag_latches_formula_work_suppression() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.update_pane_resizing(ui.ctx(), art.scale);
                    harness.paint_panes(ui, &art, bounds);
                },
            );
            output.textures_delta.clear();
        };
        render(&mut harness, vec![]);
        harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Diff, bounds)
        );
        render(&mut harness, vec![]);
        let pos = Pos2::new(450., 300.);
        let press = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut harness, vec![egui::Event::PointerMoved(pos), press]);
        assert!(
            harness.pane_resizing,
            "pressing a dock separator must suppress formula overlays/work"
        );
        let release = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut harness, vec![release]);
        assert!(!harness.pane_resizing, "releasing must resume formula work");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn overflowing_tab_keeps_body_top_fixed_when_dragging_separator() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let provider = &mut harness.book.voice_providers[0];
        provider.name = "OpenAI Whisper transcription adapter for narrow panes".into();
        let content = PaneContent::AdapterScript(adapter_editor::AdapterScript::Voice(provider.id));
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 600.));
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
        };
        render(&mut harness, vec![]);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, content.clone(), bounds)
        );
        let leaf_layout = |harness: &mut Harness| {
            let dock = harness.panes.take_dock();
            let path = dock
                .iter_all_tabs()
                .find(|(_, pane)| pane.content == content)
                .expect("speech adapter tab")
                .0;
            let leaf = dock[path.node_path()].get_leaf().expect("editor leaf");
            let layout = (leaf.viewport, leaf.scroll);
            harness.panes.put_dock(dock);
            layout
        };
        render(&mut harness, vec![]);
        let (wide, _) = leaf_layout(&mut harness);
        assert!(
            (wide.top() - art.tab_bar_height()).abs() <= 1.,
            "tab starts without overflow"
        );
        let seam = egui::pos2(wide.left() - 3., bounds.center().y);
        let narrow_seam = egui::pos2(1030., seam.y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut harness, vec![egui::Event::PointerMoved(seam)]);
        render(&mut harness, vec![button(seam, true)]);
        render(&mut harness, vec![egui::Event::PointerMoved(narrow_seam)]);
        // egui_dock applies the updated split fraction on the next layout pass.
        render(&mut harness, vec![]);
        let (narrow, _) = leaf_layout(&mut harness);
        assert!(
            narrow.width() < 250.,
            "the divider must narrow the editor: {narrow:?}"
        );
        assert_eq!(
            wide.top(),
            narrow.top(),
            "tab overflow must not push the pane body down"
        );
        render(&mut harness, vec![button(narrow_seam, false)]);
        assert_eq!(wide.top(), leaf_layout(&mut harness).0.top());

        // Overflow still scrolls within the tab row (including access to its close button).
        let tab_pos = egui::pos2(narrow.center().x, art.tab_bar_height() / 2.);
        render(&mut harness, vec![egui::Event::PointerMoved(tab_pos)]);
        render(
            &mut harness,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -120.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let (scrolled, offset) = leaf_layout(&mut harness);
        assert!(
            offset < 0.,
            "the overflowing tab row must remain scrollable"
        );
        assert_eq!(wide.top(), scrolled.top());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn split_button_opens_view_picker_and_closable_panes_show_x() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        // The view picker only offers Diff for a Git repository node.
        let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = repo;
        let size = Vec2::new(950., 640.);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.paint_panes(ui, &art, bounds);
                    harness.main_view_actions(ui, &art, size);
                },
            );
            output.textures_delta.clear();
            output
        };
        // Warm-up frame establishes pane bounds and the dock's leaf rects.
        let first = render(&mut harness, vec![]);
        assert!(!harness.panes.can_close(1));
        assert_eq!(harness.panes.tab_count(), 1);
        let columns = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures["columns"].id() => {
                    Some(mesh.calc_bounds().center())
                }
                _ => None,
            })
            .expect("columns button painted");
        let press = |pressed| egui::Event::PointerButton {
            pos: columns,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            &mut harness,
            vec![egui::Event::PointerMoved(columns), press(true)],
        );
        render(&mut harness, vec![press(false)]);
        assert!(
            !egui::Popup::is_any_open(&ctx),
            "left-click must not pop a menu"
        );
        assert_eq!(
            harness.panes.tab_count(),
            1,
            "a split waits for the view picker instead of assuming Diff"
        );
        // Drive the action the picker returns once a view is chosen.
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Diff, harness.pane_bounds),
            "a split should succeed once a view is picked"
        );
        let work = harness.panes.focused_id().expect("focused work pane");
        assert!(harness.panes.can_close(work));
        assert!(!harness.panes.can_close(1));
        let split = render(&mut harness, vec![]);
        assert!(
            split.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == "diff")),
            "the new pane should render the chosen diff view"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn clicking_the_split_toolbar_background_does_not_focus_the_pane_beneath() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 640.);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.paint_panes(ui, &art, bounds);
                    // Mirror `show_workspace`: the split toolbar is a foreground
                    // Area positioned over its own rect, so clicks on its
                    // background must hit-test to that layer, not the dock.
                    let toolbar = art.rect(split_toolbar_bounds(size));
                    egui::Area::new(egui::Id::unique("main-view-actions"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(toolbar.min)
                        .show(&ctx, |ui| harness.main_view_actions(ui, &art, size));
                },
            );
            output.textures_delta.clear();
        };
        // Warm up so the dock records leaf rects and the Area registers its rect.
        render(&mut harness, vec![]);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Files, bounds),
            "the dock should split into conversation | files"
        );
        assert!(harness.panes.focus(1), "focus the conversation pane");
        render(&mut harness, vec![]);
        render(&mut harness, vec![]);
        let focused_is_conversation = |harness: &Harness| {
            harness
                .panes
                .layout()
                .into_iter()
                .find(|leaf| leaf.focused)
                .is_some_and(|leaf| leaf.tabs.iter().any(|tab| tab.content.is_conversation()))
        };
        assert!(
            focused_is_conversation(&harness),
            "precondition: the conversation pane starts focused"
        );
        // A point in the toolbar's rounded background, between the two buttons
        // and over the body of the top-right pane.
        let point = Pos2::new(size.x - 61. + 23., 52.);
        let press = |pressed| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            &mut harness,
            vec![egui::Event::PointerMoved(point), press(true)],
        );
        render(&mut harness, vec![press(false)]);
        assert!(
            focused_is_conversation(&harness),
            "clicking the split toolbar background must not focus the pane underneath"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn secondary_click_events_reach_egui_widgets() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 200.));
        let center = std::cell::Cell::new(Pos2::ZERO);
        let secondary = std::cell::Cell::new(false);
        let render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("target");
                    center.set(response.rect.center());
                    secondary.set(secondary.get() || response.secondary_clicked());
                },
            );
            output.textures_delta.clear();
        };
        render(vec![]);
        let pos = center.get();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos), press(true)]);
        render(vec![press(false)]);
        assert!(
            secondary.get(),
            "secondary click should be observed by a button"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn files_view_renders_a_tree_and_markdown_view_renders_headings() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let root = std::env::temp_dir().join(format!("ziel-md-view-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("README.md"), "# Title\n\nBody text").unwrap();
        std::fs::write(root.join("src/lib.rs"), "fn main() {}").unwrap();
        harness.book.workspaces.push(sessions::Workspace {
            title: "Docs".into(),
            root: Some(root.clone()),
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        let workspace = harness.book.workspaces.len() - 1;
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let index = harness
            .book
            .create(workspace, None, "Docs".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = index;
        // This test asserts nested rows, so start fully expanded.
        harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        // The tree view measures its viewport on the first frame.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        output.textures_delta.clear();
        output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        output.textures_delta.clear();
        let texts: Vec<&str> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        for expected in ["README.md", "src", "lib.rs"] {
            assert!(
                texts.contains(&expected),
                "tree is missing {expected}: {texts:?}"
            );
        }
        drop(texts);
        let readme = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "README.md" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("README.md row");
        let pos = readme.center();

        // The tree's secondary click opens the app-styled file menu.
        let secondary = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(pos), secondary(true)],
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        // `Harness::ui` captures the secondary click before the tree consumes it.
        harness.tree_context_click = Some(pos);
        let mut menu = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![secondary(false)],
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        menu.textures_delta.clear();
        // A popup's first frame reserves its position; its contents draw next frame.
        let mut menu = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        menu.textures_delta.clear();
        let open = menu
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "打开" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("file context menu offers Open");
        let primary = |pressed| egui::Event::PointerButton {
            pos: open,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(open), primary(true)],
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![primary(false)],
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        assert_eq!(
            harness.pending_view,
            Some(PaneContent::Markdown(root.join("README.md"))),
            "the file context menu Open action should request a Markdown view"
        );
        harness.pending_view = None;

        harness.open_workspace_file("README.md");
        let expected = root.join("README.md");
        assert_eq!(
            harness.pending_view,
            Some(PaneContent::Markdown(expected.clone()))
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_markdown(ui, &art, screen, &expected),
        );
        output.textures_delta.clear();
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|text| text == "Title"),
            "markdown heading missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|text| text == "Body text"),
            "markdown body missing: {texts:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn set_all_open_marks_every_folder() {
        let leaf = |name: &str, path: &str| file_tree::FileNode {
            name: name.into(),
            path: path.into(),
            is_dir: false,
            children: Vec::new(),
        };
        let tree = file_tree::FileNode {
            name: String::new(),
            path: String::new(),
            is_dir: true,
            children: vec![file_tree::FileNode {
                name: "alpha".into(),
                path: "alpha".into(),
                is_dir: true,
                children: vec![
                    file_tree::FileNode {
                        name: "nested".into(),
                        path: "alpha/nested".into(),
                        is_dir: true,
                        children: vec![leaf("deep.txt", "alpha/nested/deep.txt")],
                    },
                    leaf("one.txt", "alpha/one.txt"),
                ],
            }],
        };
        let mut state = egui_ltreeview::TreeViewState::<String>::default();
        set_all_open(&tree, &mut state, true);
        assert_eq!(state.is_open(&"alpha".to_owned()), Some(true));
        assert_eq!(state.is_open(&"alpha/nested".to_owned()), Some(true));
        set_all_open(&tree, &mut state, false);
        assert_eq!(state.is_open(&"alpha".to_owned()), Some(false));
        assert_eq!(state.is_open(&"alpha/nested".to_owned()), Some(false));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_tree_default_expansion_controls_new_trees() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ziel-file-default-{}-{serial}", std::process::id()));
        std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
        std::fs::create_dir_all(root.join("beta")).unwrap();
        std::fs::write(root.join("alpha/nested/deep.txt"), "").unwrap();
        std::fs::write(root.join("beta/two.txt"), "").unwrap();

        harness.book.workspaces.push(sessions::Workspace {
            title: "Docs".into(),
            root: Some(root.clone()),
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        let workspace = harness.book.workspaces.len() - 1;
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let index = harness
            .book
            .create(workspace, None, "Docs".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = index;

        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        let texts = |harness: &mut Harness| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                // The first frame measures the tree viewport.
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| harness.paint_files(ui, &art, screen, 1),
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
            texts
        };

        harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;
        let expanded = texts(&mut harness);
        for name in ["alpha", "nested", "deep.txt", "beta", "two.txt"] {
            assert!(
                expanded.iter().any(|text| text == name),
                "expanded tree is missing {name}: {expanded:?}"
            );
        }

        harness.book.file_tree_default = file_tree::FileTreeDefault::Collapsed;
        harness.controls.file_tree_states.clear();
        let collapsed = texts(&mut harness);
        for name in ["alpha", "beta"] {
            assert!(
                collapsed.iter().any(|text| text == name),
                "collapsed tree is missing root folder {name}: {collapsed:?}"
            );
        }
        for name in ["nested", "deep.txt", "two.txt"] {
            assert!(
                !collapsed.iter().any(|text| text == name),
                "collapsed tree must hide {name}: {collapsed:?}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn opening_a_text_file_requests_an_editor_pane() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root =
            std::env::temp_dir().join(format!("ziel-editor-open-{}-{serial}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(root.join("README.md"), "# Title\n").unwrap();
        harness.book.workspaces.push(sessions::Workspace {
            title: "Code".into(),
            root: Some(root.clone()),
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        let workspace = harness.book.workspaces.len() - 1;
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let index = harness
            .book
            .create(workspace, None, "Code".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = index;

        harness.open_workspace_file("src/main.rs");
        assert_eq!(
            harness.pending_view,
            Some(PaneContent::Editor(root.join("src/main.rs")))
        );
        harness.pending_view = None;
        harness.open_workspace_file("README.md");
        assert_eq!(
            harness.pending_view,
            Some(PaneContent::Markdown(root.join("README.md")))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A collapsed folder must not swallow the following siblings: `egui_ltreeview`
    /// keeps every directory on its builder stack, so `close_dir` is mandatory even
    /// when `node()` reports the folder as closed. Regression for root folders being
    /// nested under the first folder.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn files_view_keeps_root_siblings_after_a_collapsed_nested_folder() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ziel-file-siblings-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
        std::fs::create_dir_all(root.join("beta")).unwrap();
        std::fs::write(root.join("alpha/one.rs"), "").unwrap();
        std::fs::write(root.join("beta/two.rs"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();

        harness.book.workspaces.push(sessions::Workspace {
            title: "Docs".into(),
            root: Some(root.clone()),
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        let workspace = harness.book.workspaces.len() - 1;
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let index = harness
            .book
            .create(workspace, None, "Docs".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = index;
        // This test renders nested rows, so start with every folder open.
        harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;

        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        let mut rows = Vec::new();
        for _ in 0..2 {
            // The tree view measures its viewport on the first frame.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| harness.paint_files(ui, &art, screen, 1),
            );
            output.textures_delta.clear();
            rows = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        text.visual_bounding_rect().left(),
                    )),
                    _ => None,
                })
                .collect();
        }
        let left = |name: &str| {
            rows.iter()
                .find(|(text, _)| text == name)
                .map(|(_, left)| *left)
                .unwrap_or_else(|| panic!("{name} is missing: {rows:?}"))
        };
        for name in ["alpha", "nested", "one.rs", "beta", "two.rs", "README.md"] {
            left(name);
        }
        assert!(
            (left("alpha") - left("beta")).abs() < 0.5,
            "beta must stay a root sibling of alpha, got {rows:?}"
        );
        // File rows sit a couple of pixels left of folder rows because the
        // chevron column is not drawn for leaves; both are still root-level.
        assert!(
            left("README.md") < left("alpha"),
            "root files stay on the root indent, got {rows:?}"
        );
        assert!(
            left("nested") > left("alpha") && left("two.rs") > left("beta"),
            "children must nest under their own folder, got {rows:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Every Files tab (different panes, and different tabs inside one pane)
    /// owns its expansion state. Regression for one tree state shared by the
    /// whole workspace root: collapsing a folder in one Files view also hid it
    /// in every other Files view.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn files_tabs_keep_independent_expansion_state() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ziel-file-independent-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "fn main() {}").unwrap();
        std::fs::write(root.join("README.md"), "# Title").unwrap();

        harness.book.workspaces.push(sessions::Workspace {
            title: "Docs".into(),
            root: Some(root.clone()),
            default_config: None,
            auto_memory: true,
            archived: false,
            nodes: Vec::new(),
        });
        let workspace = harness.book.workspaces.len() - 1;
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let index = harness
            .book
            .create(workspace, None, "Docs".into(), id, None);
        harness.conversations.push(Conversation::default());
        harness.selected = index;
        harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;

        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        let thread = harness.book.sessions[index].thread().id;
        let texts = |harness: &mut Harness, pane: u64| -> Vec<String> {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| harness.paint_files(ui, &art, screen, pane),
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };
        let has = |names: &[String], needle: &str| names.iter().any(|name| name == needle);

        // Two warm-up frames so the tree measures its viewport and its state is
        // materialized in the map.
        texts(&mut harness, 1);
        let first = texts(&mut harness, 1);
        assert!(has(&first, "lib.rs"), "tab 1 starts expanded: {first:?}");

        // Collapse every folder in tab 1 only.
        {
            let tree = harness.controls.file_trees[&root].as_ref().unwrap().clone();
            let state = harness
                .controls
                .file_tree_states
                .get_mut(&(thread, 1))
                .expect("tab 1 state is stored");
            set_all_open(&tree, state, false);
        }
        let collapsed = texts(&mut harness, 1);
        assert!(
            !has(&collapsed, "lib.rs"),
            "collapsing tab 1 hides its nested file: {collapsed:?}"
        );

        // A second Files tab keeps the Expanded default; a shared state would
        // inherit tab 1's explicit collapse and hide `lib.rs` here too. The
        // first frame only measures the new tab's viewport.
        texts(&mut harness, 2);
        let second = texts(&mut harness, 2);
        assert!(
            has(&second, "lib.rs"),
            "tab 2 must not inherit tab 1's collapse: {second:?}"
        );

        // Rendering the other tab must not have rewritten tab 1's state.
        texts(&mut harness, 1);
        let again = texts(&mut harness, 1);
        assert!(
            !has(&again, "lib.rs"),
            "tab 1 keeps its own collapse after tab 2 renders: {again:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Collapsing a folder through the tree state (what clicking its chevron
    /// does) must leave its siblings visible. The builder stack must be closed
    /// for closed directories too.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn collapsing_a_root_folder_keeps_its_siblings_visible() {
        let ctx = egui::Context::default();
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "ziel-file-collapse-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
        std::fs::create_dir_all(root.join("beta")).unwrap();
        std::fs::write(root.join("alpha/one.txt"), "").unwrap();
        std::fs::write(root.join("alpha/nested/deep.txt"), "").unwrap();
        std::fs::write(root.join("beta/two.txt"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();
        let tree = file_tree::scan(&root).expect("scan");

        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut state = egui_ltreeview::TreeViewState::<String>::default();
        state.set_openness("alpha".to_owned(), false);
        let rows = std::cell::RefCell::new(Vec::<(Rect, String)>::new());
        let a11y_rows = std::cell::RefCell::new(Vec::<A11yTreeRow>::new());
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        for _ in 0..2 {
            // The first frame measures the viewport before rows are drawn.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let tree_ctx = TreeCtx {
                        art: &art,
                        rows: &rows,
                        a11y_rows: &a11y_rows,
                        default_open: file_tree::FileTreeDefault::Expanded,
                    };
                    let id = ui.make_persistent_id("file-tree-collapse-test");
                    let _ =
                        egui_ltreeview::TreeView::new(id).show_state(ui, &mut state, |builder| {
                            show_file_tree(&tree, builder, &tree_ctx, 0)
                        });
                },
            );
            output.textures_delta.clear();
        }
        let rows = rows.borrow();
        let paths: Vec<&str> = rows.iter().map(|(_, path)| path.as_str()).collect();
        assert!(paths.contains(&"beta/two.txt"), "got {paths:?}");
        assert!(paths.contains(&"README.md"), "got {paths:?}");
        assert!(
            !paths.contains(&"alpha/one.txt") && !paths.contains(&"alpha/nested/deep.txt"),
            "a collapsed folder must hide its children: {paths:?}"
        );
        let accessible = a11y_rows.borrow();
        let alpha = accessible
            .iter()
            .find(|row| row.path == "alpha")
            .expect("collapsed directory has an accessibility row");
        assert!(alpha.is_dir && !alpha.open);
        assert_eq!(alpha.depth, 0);
        let two = accessible
            .iter()
            .find(|row| row.path == "beta/two.txt")
            .expect("file has an accessibility row");
        assert!(!two.is_dir && two.depth == 1);
        assert!(
            accessible.iter().all(|row| row.path != "alpha/one.txt"),
            "hidden children must not be exposed to accessibility: {accessible:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn markdown_pane_rasterizes_a_mermaid_fence_instead_of_showing_source() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let path =
            std::env::temp_dir().join(format!("ziel-mermaid-pane-{}.md", std::process::id()));
        harness.markdown_docs.insert(
            path.clone(),
            Ok("# Diagram\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```mermaid\ngraph TD\nA-->B\n```\n".into()),
        );
        let textures = load_art(&ctx, false);
        let known: std::collections::HashSet<_> =
            textures.values().map(|texture| texture.id()).collect();
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480., 600.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_markdown(ui, &art, screen, &path),
        );
        fn textured(shape: &egui::Shape) -> Option<egui::TextureId> {
            match shape {
                egui::Shape::Rect(rect) => rect.brush.as_ref().map(|brush| brush.fill_texture_id),
                egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(textured),
                _ => None,
            }
        }
        let mermaid = output
            .shapes
            .iter()
            .filter_map(|shape| textured(&shape.shape))
            .find(|texture| !known.contains(texture))
            .expect("the mermaid fence should be drawn as a textured rect");
        let raster = output
            .textures_delta
            .set
            .get(&mermaid)
            .and_then(|deltas| deltas.first())
            .map(|delta| delta.image.size())
            .expect("the image should use the new raster texture");
        assert!(
            raster[0] > 100 && raster[1] > 100,
            "unexpected raster size {raster:?}"
        );
        output.textures_delta.clear();
        let texts: Vec<&str> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"Diagram"), "heading missing: {texts:?}");
        assert!(
            !texts.iter().any(|text| text.contains("graph TD")),
            "the diagram source leaked into a code block: {texts:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn markdown_pane_renders_inline_math() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let path = PathBuf::from("math-pane-test.md");
        harness
            .markdown_docs
            .insert(path.clone(), Ok("# Math\n\n$E=mc^2$\n".into()));
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| harness.paint_markdown(ui, &art, screen, &path),
            );
            output.textures_delta.clear();
        }
        assert!(
            harness.math.layout_call_count() >= 1,
            "the Markdown pane should route inline math through the math cache"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn closing_a_work_pane_leaves_the_conversation_alive() {
        let mut panes = panes::PaneTree::conversation();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 640.));
        panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(panes.split_focused(Direction::Down, PaneContent::Files, bounds));
        let work = panes.focused_id().expect("new pane is focused");
        assert!(panes.close(work));
        assert_eq!(panes.tab_count(), 1);
        assert!(!panes.close(1), "the conversation pane cannot be closed");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn composer_keeps_controls_on_both_sides_of_a_long_draft_when_window_shrinks() {
        const LINE: &str = "A long draft that wraps and scrolls.";
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.draft = format!("{LINE}\n").repeat(20);
        let textures = load_art(&ctx, false);
        for size in [Vec2::new(950., 640.), Vec2::new(650., 435.)] {
            let viewport = Rect::from_min_size(Pos2::ZERO, size);
            let scale = (size.x / 950.).clamp(0.68, 1.);
            let art = Art {
                origin: viewport.min,
                scale,
                font_scale: 1.,
                colors: Palette::new(false),
                textures: &textures,
            };
            let layout = WindowLayout::new(size / scale, 1., 280.);
            let chat_left = layout.left * scale;
            let mut render = || {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ui| harness.chat(ui, &art, layout),
                )
            };
            // Resolve the bottom panel's measured height after resize.
            render().textures_delta.clear();
            let mut output = render();
            output.textures_delta.clear();
            let draft = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text().starts_with(LINE) => {
                        Some(shape.clip_rect)
                    }
                    _ => None,
                })
                .expect("composer should paint the draft");
            let icon_rect = |name| {
                let texture_id = textures[name].id();
                let (rect, clip) = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Mesh(mesh)
                            if mesh.texture_id == texture_id
                                && mesh
                                    .calc_bounds()
                                    .intersects(draft.expand2(Vec2::new(size.x, 0.))) =>
                        {
                            Some((mesh.calc_bounds(), shape.clip_rect))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("composer should paint the {name} icon"));
                assert!(
                    clip.contains_rect(rect),
                    "{name} icon is clipped: {rect:?} in {clip:?}"
                );
                assert!(rect.left() >= chat_left && rect.bottom() < viewport.bottom());
                rect
            };
            let left = ["share", "crop", "volume-x"].map(icon_rect);
            let right = ["mic", "arrow-up-circle", "plus-circle"].map(icon_rect);
            assert!(left.iter().all(|rect| rect.right() <= draft.left()));
            assert!(right.iter().all(|rect| rect.left() >= draft.right()));
            for rail in [left, right] {
                for pair in rail.windows(2) {
                    assert_eq!(pair[0].center().x, pair[1].center().x);
                    assert!(pair[0].bottom() <= pair[1].top());
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn toast_icons_are_textured_and_toasts_block_the_control_below() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let behind = Rect::from_min_max(egui::pos2(600., 480.), screen.max);
        harness.status = Notice::Error("请求失败".into());
        let mut render = |events| {
            let mut clicked = false;
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    clicked |= ui
                        .interact(behind, Id::unique("under-toast"), Sense::click())
                        .clicked();
                    harness.flush_status(ui.ctx());
                    harness.toast_textures.show(ui.ctx(), &mut harness.toasts);
                },
            );
            frame.textures_delta.clear();
            (frame, clicked)
        };
        for _ in 0..24 {
            render(vec![]);
        }
        let (frame, _) = render(vec![]);
        let mut texts = Vec::new();
        let mut icons = Vec::new();
        for shape in &frame.shapes {
            match &shape.shape {
                egui::Shape::Text(text) => texts.push(text.galley.text()),
                egui::Shape::Mesh(mesh) => icons.push(mesh),
                _ => {}
            }
        }
        assert_eq!(texts, ["请求失败"], "only the caption uses font glyphs");
        let [level, close] = icons.as_slice() else {
            panic!("expected one texture per icon, got {}", icons.len());
        };
        assert_ne!(level.texture_id, close.texture_id);
        assert!(level.calc_bounds().right() < close.calc_bounds().left());
        assert_eq!(
            level.vertices[0].color,
            ctx.global_style().visuals.error_fg_color
        );
        let body = level
            .calc_bounds()
            .center()
            .lerp(close.calc_bounds().center(), 0.5);
        let close = close.calc_bounds().center();
        let outside = egui::pos2(610., body.y);
        let mut click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            render(vec![egui::Event::PointerMoved(pos)]);
            render(vec![button(true)]).1 | render(vec![button(false)]).1
        };
        assert!(click(outside), "uncovered controls remain clickable");
        assert!(
            !click(body),
            "clicking the toast body must not reach the control behind it"
        );
        assert!(
            !click(close),
            "closing a toast must not also click the control behind it"
        );
        for _ in 0..24 {
            render(vec![]);
        }
        assert!(harness.toasts.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn status_text_becomes_a_bottom_right_toast() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        harness.status = "通知在右下角堆叠".into();
        let mut output = None;
        for _ in 0..30 {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    harness.flush_status(ui.ctx());
                    harness.toast_textures.show(ui.ctx(), &mut harness.toasts);
                },
            );
            frame.textures_delta.clear();
            output = Some(frame);
        }
        let toast = output
            .expect("frames rendered")
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "通知在右下角堆叠" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("status text is shown as a toast");
        assert!(
            toast.center().x > screen.center().x && toast.center().y > screen.center().y,
            "toast should sit in the bottom-right: {toast:?}"
        );
        assert!(screen.contains_rect(toast));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn long_toast_rewraps_inside_a_resized_viewport() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let caption = format!(
            "A very long notification: {}",
            "provider-detail-".repeat(35)
        );
        harness.status = Notice::Error(caption.clone().into());
        let mut render = |width| {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 480.));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    harness.flush_status(ui.ctx());
                    harness.toast_textures.show(ui.ctx(), &mut harness.toasts);
                },
            );
            output.textures_delta.clear();
            output
        };
        for _ in 0..24 {
            render(900.);
        }
        let mut width_before = None;
        for width in [900., 300.] {
            let output = render(width);
            let caption = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text().starts_with("A very long") => {
                        Some(text)
                    }
                    _ => None,
                })
                .expect("visible notification caption");
            assert!(caption.galley.rows.len() > 1);
            let rect = caption.visual_bounding_rect();
            assert!(
                rect.left() > 0. && rect.right() < width && rect.bottom() < 480.,
                "toast must fit a {width}-point window: {rect:?}"
            );
            if let Some(before) = width_before {
                assert!(
                    rect.width() < before,
                    "the active toast must reflow immediately"
                );
            }
            width_before = Some(rect.width());
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_hosted_speech_key_is_localized_and_does_not_open_the_mic() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        harness.book.voice_providers = voice::default_voice_providers();
        for lang in [i18n::Lang::Zh, i18n::Lang::En] {
            harness.book.language = lang;
            harness.toggle_voice(&ctx);
            assert!(matches!(harness.voice, VoiceInput::Idle));
            assert!(matches!(&harness.status, Notice::Error(text)
                if text.as_ref() == i18n::t(lang, Key::VoiceCredentialRequired)));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ai_config_menu_lists_model_thinking_permission_and_web_search() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 300.));
        let render = |harness: &mut Harness| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    ..Default::default()
                },
                |ui| {
                    let height = ui.available_height();
                    harness.composer(ui, &art, height)
                },
            );
            out.textures_delta.clear();
            out
        };
        let click = |harness: &mut Harness, pos: Pos2| {
            let mut frame = |events: Vec<egui::Event>| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let height = ui.available_height();
                        harness.composer(ui, &art, height)
                    },
                );
                out.textures_delta.clear();
                out
            };
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ]);
            frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }]);
            frame(vec![])
        };
        let text_rect = |out: &egui::FullOutput, label: &str| {
            out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let out = render(&mut harness);
        let config = textures["sliders-horizontal"].id();
        let icon = out
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == config => Some(mesh.calc_bounds()),
                _ => None,
            })
            .expect("composer right rail should paint the AI config icon");
        let out = click(&mut harness, icon.center());
        for label in ["模型", "思考强度", "思考模式：关", "权限", "联网搜索：关"]
        {
            assert!(
                text_rect(&out, label).is_some(),
                "config menu missing {label}"
            );
        }
        // Web search now lives in this menu and toggles the shared flag.
        assert!(!harness.book.sessions[3].config.web_search_enabled);
        let web_row = text_rect(&out, "联网搜索：关").expect("web row").center();
        click(&mut harness, web_row);
        assert!(harness.book.sessions[3].config.web_search_enabled);
        assert!(!harness.book.sessions[0].config.web_search_enabled);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ai_config_submenus_render_vendors_models_and_scopes() {
        // Each submenu gets its own context so a single menu_button click opens it cleanly.
        let open = |label: &str, fill: fn(&mut egui::Ui, &mut AiConfig)| -> Vec<String> {
            let ctx = egui::Context::default();
            let mut config = AiConfig::default();
            let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(400., 400.));
            let mut frame = |events: Vec<egui::Event>| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.menu_button(label, |ui| fill(ui, &mut config));
                    },
                );
                out.textures_delta.clear();
                out
            };
            let first = frame(vec![]);
            let row = first
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("submenu menu_button painted");
            let press = |pressed| egui::Event::PointerButton {
                pos: row,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(row), press(true)]);
            frame(vec![press(false)]);
            let out = frame(vec![]);
            out.shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                    _ => None,
                })
                .collect()
        };
        let has = |texts: &Vec<String>, label: &str| {
            texts
                .iter()
                .any(|t| t == label || t.starts_with(&format!("{label}  ✓")))
        };
        let models = open("模型", |ui, config| {
            ai_config::model_submenu(ui, config, &provider::test_catalog(), i18n::Lang::Zh)
        });
        for label in ["OpenAI", "Anthropic", "GPT-5.2", "Claude Opus 4.5"] {
            assert!(has(&models, label), "model submenu missing {label}");
        }
        let perms = open("权限", |ui, config| {
            ai_config::permission_submenu(ui, config, i18n::Lang::Zh)
        });
        assert!(has(&perms, "完全控制"));
        assert!(has(&perms, "仅聊天"));
        let hint = if cfg!(target_arch = "wasm32") {
            "浏览器版不提供本机 shell 或文件工具"
        } else {
            "计划：只读文件工具"
        };
        assert!(
            perms.iter().any(|text| text.contains(hint)),
            "permission hint missing: {perms:?}"
        );
        let thinking = open("思考强度", |ui, config| {
            let catalog = provider::test_catalog();
            config.select_model(&catalog[0]);
            ai_config::thinking_submenu(ui, config, &catalog)
        });
        assert!(has(&thinking, "GPT-5.2"));
        assert!(has(&thinking, "低"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn session_management_uses_the_normal_lucide_tile() {
        let textures = load_art(&egui::Context::default(), false);
        assert_eq!(textures["git-branch"].size(), textures["git-merge"].size());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn web_search_icon_left_the_toolbar() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 300.))),
                ..Default::default()
            },
            |ui| harness.main_view_actions(ui, &art, Vec2::new(900., 300.)),
        );
        out.textures_delta.clear();
        let globe = textures["globe"].id();
        assert!(
            !out.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Mesh(mesh) if mesh.texture_id == globe)),
            "globe should no longer sit in the top-right toolbar"
        );
        let columns = textures["columns"].id();
        assert!(
            out.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Mesh(mesh) if mesh.texture_id == columns)),
            "split buttons must stay in the toolbar"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn empty_draft_shows_no_scrollbar_but_a_long_draft_scrolls() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(600., 200.));
        // Mirrors the composer's draft ScrollArea; returns (content_size, viewport_rect).
        let measure = |harness: &mut Harness| -> (Vec2, Rect) {
            let mut got = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    ..Default::default()
                },
                |ui| {
                    let rail_width = 24. * art.scale;
                    let edit_height = 3. * rail_width + 2. * ui.spacing().item_spacing.y;
                    let out = egui::ScrollArea::vertical()
                        .id_salt("draft-regression")
                        .max_height(edit_height)
                        .min_scrolled_height(edit_height)
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.add(harness.draft_edit(&art));
                        });
                    got = Some((out.content_size, out.inner_rect));
                },
            );
            output.textures_delta.clear();
            got.expect("draft scroll area ran")
        };
        harness.draft = String::new();
        let (content, inner) = measure(&mut harness);
        assert!(
            content.y <= inner.height() + 0.5,
            "empty draft must not overflow its viewport: {} > {}",
            content.y,
            inner.height()
        );
        harness.draft = "line\n".repeat(40);
        let (content, inner) = measure(&mut harness);
        assert!(
            content.y > inner.height(),
            "a long draft must still scroll: {} <= {}",
            content.y,
            inner.height()
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn screenshot_notice_is_shown_only_after_save_and_does_not_move_the_composer() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(650., 435.);
        let layout = WindowLayout::new(size, 1., 220.);
        let render = |harness: &mut Harness| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| harness.chat(ui, &art, layout),
            );
            output.textures_delta.clear();
            output
        };
        let send_button = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh)
                        if mesh.texture_id == textures["arrow-up-circle"].id() =>
                    {
                        Some(mesh.calc_bounds())
                    }
                    _ => None,
                })
                .expect("composer should show send button")
        };
        render(&mut harness);
        let before = send_button(&render(&mut harness));
        harness.request_window_screenshot(&ctx);
        harness.poll_image_job();
        assert!(matches!(&harness.status, Notice::Text(text) if text == "正在截图…"));
        let pending = render(&mut harness);
        assert_eq!(send_button(&pending), before);
        let screenshot = pending
            .viewport_output
            .into_values()
            .flat_map(|viewport| viewport.commands)
            .find_map(|command| match command {
                egui::ViewportCommand::Screenshot(callback) => Some(callback),
                _ => None,
            })
            .expect("window should receive a screenshot command");
        screenshot.complete(Arc::new(egui::ColorImage::filled([4, 3], Color32::WHITE)));
        harness.poll_image_job();
        let Notice::SavedImage(ImageKind::Screenshot, path) = &harness.status else {
            panic!("save should publish a screenshot path");
        };
        let png = image::open(path);
        std::fs::remove_file(path).unwrap();
        let png = png.unwrap();
        assert_eq!((png.width(), png.height()), (4, 3));
        // Saved images are an action link in the composer rather than a transient toast.
        harness.flush_status(&ctx);
        let done = render(&mut harness);
        assert_eq!(send_button(&done), before);
        assert!(done.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().starts_with("截图完成，图片路径："))));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn opening_a_sidebar_session_reviews_only_that_sessions_result() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let workspace = CHAT_NAMES.len();
        let unread_failure = TaskStatus::Completed {
            outcome: Outcome::Failure,
            seen: false,
        };
        harness.conversations[workspace].task_status = unread_failure;
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        Vec2::new(SIDEBAR_WIDTH, 435.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| harness.sidebar(ui, &art),
            );
            output.textures_delta.clear();
            output
        };
        let output = render(&mut harness, vec![]);
        let click = |harness: &mut Harness, title: &str| {
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == title => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("sidebar session should have a title");
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            render(harness, vec![egui::Event::PointerMoved(pos), button(true)]);
            render(harness, vec![button(false)]);
        };
        click(&mut harness, CHAT_NAMES[1]);
        assert_eq!(harness.conversation_index(), 1);
        assert_eq!(
            harness.conversations[1].task_status,
            TaskStatus::Completed {
                outcome: Outcome::Success,
                seen: true
            }
        );
        assert_eq!(harness.conversations[workspace].task_status, unread_failure);
        click(&mut harness, "Programming an edi...");
        assert_eq!(harness.conversation_index(), workspace);
        assert!(harness.selected_chats.is_empty());
        assert_eq!(
            harness.conversations[workspace].task_status,
            TaskStatus::Completed {
                outcome: Outcome::Failure,
                seen: true
            }
        );
        assert_eq!(
            harness.conversations[workspace].llm_connection,
            Some(LlmConnection::Disconnected)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_headers_and_chats_share_a_left_inset_and_outline_style() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH, 435.));
        let render = |harness: &mut Harness, time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(sidebar),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| harness.sidebar(ui, &art),
            );
            output.textures_delta.clear();
            output
        };
        let at_rest = render(&mut harness, 0., vec![]);
        let title_y = |title: &str| {
            at_rest
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == title => {
                        Some(text.visual_bounding_rect().center().y)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing sidebar title {title}"))
        };
        let y = title_y(CHAT_NAMES[0]);
        let outlines = |output: &egui::FullOutput, center_y, height| {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(outline)
                        if outline.rect.y_range().contains(center_y)
                            && outline.rect.height() == height
                            && outline.stroke.width > 0.
                            && outline.blur_width == 0. =>
                    {
                        assert!(shape.clip_rect.contains_rect(outline.rect));
                        Some(outline.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let outline = |output: &egui::FullOutput, center_y, height| {
            let Ok([border]) = <[_; 1]>::try_from(outlines(output, center_y, height)) else {
                panic!("expected exactly one border around the sidebar row at y={center_y}");
            };
            assert_eq!(border.rect.left(), sidebar.left() + 5. * art.scale);
            assert_eq!(border.rect.right(), sidebar.right());
            assert_eq!(border.fill, Color32::TRANSPARENT);
            assert_eq!(border.stroke, Stroke::new(2. * art.scale, art.colors.ink));
            assert_eq!(border.stroke_kind, StrokeKind::Inside);
            border
        };
        assert!(outlines(&at_rest, y, 33.).is_empty());
        let hover = |harness: &mut Harness, time, x, y| {
            render(
                harness,
                time,
                vec![egui::Event::PointerMoved(Pos2::new(x, y))],
            )
        };
        let hovered = outline(&hover(&mut harness, 0.1, 40., y), y, 33.);
        for (time, x) in [(0.2, sidebar.right() - 1.), (0.3, sidebar.left() + 1.)] {
            assert_eq!(outline(&hover(&mut harness, time, x, y), y, 33.), hovered);
        }
        let dot = at_rest
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Circle(dot) if dot.fill == Color32::from_rgb(55, 146, 0) => Some(dot),
                _ => None,
            })
            .expect("chat status dot is visible");
        assert!(dot.center.x - dot.radius - dot.stroke.width / 2. >= hovered.rect.left() + 7.);
        let settled = render(&mut harness, 0.4, vec![]);
        let shadows = settled.shapes.iter().filter(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(shadow)
                if (shadow.rect.width() - hovered.rect.width()).abs() < 0.01
                    && shadow.rect.y_range().contains(y)
                    && shadow.blur_width > 0.)
        });
        assert_eq!(shadows.count(), 2);
        assert!(
            outlines(
                &render(&mut harness, 0.5, vec![egui::Event::PointerGone]),
                y,
                33.
            )
            .is_empty()
        );
        for (title, time) in [("Chat", 0.6), ("Workspace", 0.7)] {
            let header_y = title_y(title);
            assert!(outlines(&at_rest, header_y, 29.).is_empty());
            let output = hover(&mut harness, time, sidebar.left() + 1., header_y);
            let header = outline(&output, header_y, 29.);
            assert_eq!(header.rect.x_range(), hovered.rect.x_range());
            assert_eq!(header.stroke, hovered.stroke);
            assert_eq!(header.corner_radius, hovered.corner_radius);
            let arrow = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh)
                        if mesh.texture_id == textures["chevron-down"].id()
                            && mesh.calc_bounds().y_range().contains(header_y) =>
                    {
                        Some(mesh.calc_bounds())
                    }
                    _ => None,
                })
                .expect("header expansion arrow is visible");
            assert!(arrow.left() >= header.rect.left() + 7.);
            assert_eq!(arrow.center().x, dot.center.x);
            let sort_hover = hover(&mut harness, time + 0.02, sidebar.right() - 20., header_y);
            assert_eq!(outline(&sort_hover, header_y, 29.), header);
        }

        harness.selected = 0;
        harness.selected_chats = vec![0];
        let selected = render(&mut harness, 0.8, vec![]);
        assert!(selected.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(fill) if fill.rect == hovered.rect && fill.fill == art.colors.paper)
        }));
        assert_eq!(outline(&selected, y, 33.), hovered);
        assert_eq!(outline(&hover(&mut harness, 0.9, 40., y), y, 33.), hovered);
        assert_eq!(
            outline(
                &render(&mut harness, 1., vec![egui::Event::PointerGone]),
                y,
                33.
            ),
            hovered
        );

        // Named workspaces and their sessions stay flat: same left edge and outline
        // width as group headers/Chat rows, and status circles in the same column.
        let workspace_index = CHAT_NAMES.len();
        harness.conversations[workspace_index].task_status = TaskStatus::Working;
        harness.conversations[workspace_index].llm_connection = None;
        let flat = render(&mut harness, 1.1, vec![]);
        let ws_header_y = title_y("示例工作区");
        let ws_header = outline(
            &hover(&mut harness, 1.2, sidebar.left() + 1., ws_header_y),
            ws_header_y,
            29.,
        );
        assert_eq!(ws_header.rect.x_range(), hovered.rect.x_range());
        let ws_row_y = title_y("Programming an edi...");
        let ws_row = outline(
            &hover(&mut harness, 1.3, sidebar.left() + 1., ws_row_y),
            ws_row_y,
            33.,
        );
        assert_eq!(ws_row.rect.x_range(), hovered.rect.x_range());
        let ws_dot = flat
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Circle(dot)
                    if dot.fill == Color32::WHITE && (dot.center.y - ws_row_y).abs() < 16. =>
                {
                    Some(dot)
                }
                _ => None,
            })
            .expect("workspace status dot is visible");
        assert_eq!(ws_dot.center.x, dot.center.x);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ctrl_click_selects_chats_and_one_right_drag_archives_them_together() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH, 435.));
        let render = |harness: &mut Harness, time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(sidebar),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.advance_archive(ui.ctx(), art.scale);
                    harness.sidebar(ui, &art);
                },
            );
            output.textures_delta.clear();
            output
        };
        let initial = render(&mut harness, 0., vec![]);
        let pos = |title: &str| {
            initial
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == title => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("chat title should be visible")
        };
        let selected_fill = |output: &egui::FullOutput, y: f32| {
            output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(fill)
                if fill.rect.y_range().contains(y) && fill.fill == art.colors.paper && fill.rect.height() == 33.))
        };
        let click = |harness: &mut Harness, time, title: &str, ctrl| {
            let position = pos(title);
            let button = |pressed| egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: if ctrl {
                    egui::Modifiers::CTRL
                } else {
                    egui::Modifiers::NONE
                },
            };
            render(harness, time - 0.005, vec![button(false)]);
            render(
                harness,
                time,
                vec![
                    egui::Event::ModifiersChanged(if ctrl {
                        egui::Modifiers::CTRL
                    } else {
                        egui::Modifiers::NONE
                    }),
                    egui::Event::PointerMoved(position),
                ],
            );
            render(harness, time + 0.01, vec![button(true)]);
            render(harness, time + 0.02, vec![button(false)]);
        };
        let [first, second] = [CHAT_NAMES[1], CHAT_NAMES[2]];
        click(&mut harness, 0.1, first, true);
        assert_eq!(harness.selected_chats, vec![1, 3]);
        assert_eq!(harness.conversation_index(), 3);
        click(&mut harness, 0.2, second, true);
        assert_eq!(harness.selected_chats, vec![1, 2, 3]);
        click(&mut harness, 0.3, first, true);
        assert_eq!(harness.selected_chats, vec![2, 3]);
        click(&mut harness, 0.4, first, true);
        let selected = render(&mut harness, 0.46, vec![]);
        assert_eq!(harness.selected_chats, vec![1, 2, 3]);
        for y in [pos(first).y, pos(second).y, pos(CHAT_NAMES[3]).y] {
            assert!(selected_fill(&selected, y));
        }

        let position = pos(second);
        let button = |pressed, point| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut harness, 0.5, vec![egui::Event::PointerMoved(position)]);
        render(&mut harness, 0.51, vec![button(true, position)]);
        let destination = position + Vec2::new(ARCHIVE_DISTANCE + 30., 0.);
        render(
            &mut harness,
            0.55,
            vec![egui::Event::PointerMoved(destination)],
        );
        let dragging = render(
            &mut harness,
            0.56,
            vec![egui::Event::PointerMoved(destination)],
        );
        for y in [pos(first).y, pos(second).y, pos(CHAT_NAMES[3]).y] {
            assert!(dragging.shapes.iter().any(
                |shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
                if mesh.texture_id == textures["chevrons-right"].id()
                    && mesh.calc_bounds().y_range().contains(y)
                    && mesh.calc_bounds().left() > 180.)
            ));
        }
        assert!(
            harness
                .book
                .sessions
                .iter()
                .all(|session| !session.archived)
        );
        render(
            &mut harness,
            0.57,
            vec![egui::Event::PointerMoved(destination)],
        );
        render(
            &mut harness,
            0.61,
            vec![
                egui::Event::PointerMoved(destination),
                button(false, destination),
            ],
        );
        render(&mut harness, 0.9, vec![]);
        assert_eq!(
            harness.book.sessions[..CHAT_NAMES.len()]
                .iter()
                .map(|s| s.archived)
                .collect::<Vec<_>>(),
            [false, true, true, true]
        );
        assert_eq!(harness.conversation_index(), 0);
        assert_eq!(harness.selected_chats, vec![0]);

        click(&mut harness, 1.1, second, true);
        click(&mut harness, 1.2, CHAT_NAMES[0], false);
        assert_eq!(harness.conversation_index(), 0);
        assert_eq!(harness.selected_chats, vec![0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_archive_works_for_selected_and_hovered_chats_without_switching() {
        for row in [3, 0] {
            assert_sidebar_archive_swipe(row);
        }
    }

    /// Workspace headers and workspace-session rows use the same right-drag
    /// archive gesture as Chat rows. Both must disappear after the animation
    /// and keep the current Chat selection stable.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn workspace_header_and_session_swipes_archive_their_rows() {
        for header in [true, false] {
            let ctx = egui::Context::default();
            let mut harness = Harness::new(&ctx);
            let textures = load_art(&ctx, false);
            let art = Art {
                origin: Pos2::ZERO,
                scale: 1.,
                font_scale: 1.,
                colors: Palette::new(false),
                textures: &textures,
            };
            let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(650., 435.));
            let sidebar =
                Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH, viewport.height()));
            let render = |harness: &mut Harness, time, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        harness.advance_archive(ui.ctx(), art.scale);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar), |ui| {
                            harness.sidebar(ui, &art)
                        });
                    },
                );
                output.textures_delta.clear();
                output
            };
            let at_rest = render(&mut harness, 0., vec![]);
            let initial_selection = harness.selected;
            let name = if header {
                "示例工作区".to_owned()
            } else {
                harness.book.sessions[CHAT_NAMES.len()].title.clone()
            };
            let y = at_rest
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => {
                        Some(text.visual_bounding_rect().center().y)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("sidebar row {name:?} is visible"));
            let child_name = harness.book.sessions[CHAT_NAMES.len()].title.clone();
            let child_left = |output: &egui::FullOutput| {
                output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == child_name => {
                        Some(text.visual_bounding_rect().left())
                    }
                    _ => None,
                })
            };
            let child_left_at_rest = child_left(&at_rest);
            let start = Pos2::new(sidebar.left() + 12., y);
            let button = |pressed: bool, pos: Pos2| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            render(&mut harness, 0.1, vec![egui::Event::PointerMoved(start)]);
            render(&mut harness, 0.11, vec![button(true, start)]);
            let destination = start + Vec2::new(ARCHIVE_DISTANCE + 30., 0.);
            render(
                &mut harness,
                0.15,
                vec![egui::Event::PointerMoved(destination)],
            );
            let expected = if header {
                ArchiveTarget::Workspace(1)
            } else {
                ArchiveTarget::Sessions(vec![CHAT_NAMES.len()])
            };
            assert_eq!(
                harness
                    .archive_swipe
                    .as_ref()
                    .map(|swipe| swipe.target.clone()),
                Some(expected),
                "the gesture should target the {name:?} row"
            );
            render(
                &mut harness,
                0.16,
                vec![egui::Event::PointerMoved(destination)],
            );
            let dragged = render(
                &mut harness,
                0.17,
                vec![egui::Event::PointerMoved(destination)],
            );
            assert!(
                dragged.shapes.iter().any(|shape| matches!(
                    &shape.shape,
                    egui::Shape::Mesh(mesh)
                        if mesh.texture_id == textures["chevrons-right"].id()
                            && mesh.calc_bounds().y_range().contains(y)
                            && mesh.calc_bounds().left() > SIDEBAR_WIDTH
                )),
                "the dragged {name:?} row should shift past the sidebar edge"
            );
            if header {
                let before =
                    child_left_at_rest.expect("the workspace session is visible before the swipe");
                let after = child_left(&dragged)
                    .expect("the workspace session stays painted during the swipe");
                assert!(
                    after > before + 20.,
                    "sessions under a dragged workspace must follow its exit animation"
                );
            }
            render(
                &mut harness,
                0.6,
                vec![
                    egui::Event::PointerMoved(destination),
                    button(false, destination),
                ],
            );
            render(&mut harness, 0.9, vec![]);
            if header {
                assert!(harness.book.workspaces[1].archived);
                assert!(!harness.book.is_visible(CHAT_NAMES.len()));
            } else {
                assert!(harness.book.sessions[CHAT_NAMES.len()].archived);
            }
            assert_eq!(
                harness.selected, initial_selection,
                "archiving must not switch Chat sessions"
            );
            let after = render(&mut harness, 1.0, vec![]);
            assert!(
                !after.shapes.iter().any(|shape| matches!(
                    &shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == name
                )),
                "the archived row should leave the sidebar"
            );
        }
    }

    /// A node row archives hierarchically: the node and every child session
    /// follow the same right-drag slide, then disappear together while the
    /// direct workspace session stays visible.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn node_swipe_archives_the_node_and_its_child_sessions() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let node = harness
            .book
            .add_node(1, "Core", "crates/core", "node prompt", true)
            .unwrap();
        let id = harness.book.reserve(&mut *harness.store).unwrap();
        let node_session = harness
            .book
            .create(1, Some(node), "Node session".into(), id, None);
        harness.conversations.push(Conversation::default());
        assert!(harness.book.is_visible(node_session));
        let direct = harness
            .book
            .sessions
            .iter()
            .position(|session| session.workspace == 1 && session.node.is_none())
            .expect("example workspace has a direct session");
        let direct_title = harness.book.sessions[direct].title.clone();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(650., 435.));
        let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH, viewport.height()));
        let render = |harness: &mut Harness, time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.advance_archive(ui.ctx(), art.scale);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar), |ui| {
                        harness.sidebar(ui, &art)
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let at_rest = render(&mut harness, 0., vec![]);
        let node_label = "Core · crates/core";
        let y = at_rest
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == node_label => {
                    Some(text.visual_bounding_rect().center().y)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("node row {node_label:?} is visible"));
        let child_left = |output: &egui::FullOutput| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Node session" => {
                    Some(text.visual_bounding_rect().left())
                }
                _ => None,
            })
        };
        let child_before = child_left(&at_rest).expect("node session is visible");
        let has_icon = |output: &egui::FullOutput, name: &str| {
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Mesh(mesh)
                    if mesh.texture_id == textures[name].id()
                        && mesh.calc_bounds().y_range().contains(y))
            })
        };
        assert!(
            has_icon(&at_rest, "plus-circle"),
            "the node's create button stays visible"
        );
        assert!(
            !has_icon(&at_rest, "archive"),
            "archive affordances stay hidden until hover"
        );
        let start = Pos2::new(sidebar.left() + 12., y);
        let hovered = render(&mut harness, 0.05, vec![egui::Event::PointerMoved(start)]);
        assert!(
            has_icon(&hovered, "chevrons-right"),
            "hover shows the handle"
        );
        assert!(
            has_icon(&hovered, "archive"),
            "hover shows the archive icon"
        );
        assert!(has_icon(&hovered, "plus-circle"));
        let button = |pressed: bool, pos: Pos2| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut harness, 0.1, vec![egui::Event::PointerMoved(start)]);
        render(&mut harness, 0.11, vec![button(true, start)]);
        let destination = start + Vec2::new(ARCHIVE_DISTANCE + 30., 0.);
        render(
            &mut harness,
            0.15,
            vec![egui::Event::PointerMoved(destination)],
        );
        assert_eq!(
            harness
                .archive_swipe
                .as_ref()
                .map(|swipe| swipe.target.clone()),
            Some(ArchiveTarget::Node { workspace: 1, node })
        );
        let dragged = render(
            &mut harness,
            0.17,
            vec![egui::Event::PointerMoved(destination)],
        );
        let child_after = child_left(&dragged).expect("child session follows the node");
        assert!(
            child_after > child_before + 20.,
            "child sessions must follow a dragged node row"
        );
        render(
            &mut harness,
            0.6,
            vec![
                egui::Event::PointerMoved(destination),
                button(false, destination),
            ],
        );
        render(&mut harness, 0.9, vec![]);
        assert!(harness.book.archived_nodes.contains(&node));
        assert!(
            !harness.book.is_visible(node_session),
            "sessions under an archived node are hidden"
        );
        assert!(
            harness.book.is_visible(direct),
            "direct workspace sessions stay visible"
        );
        let after = render(&mut harness, 1.0, vec![]);
        let text: String = after
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !text.contains(node_label),
            "archived node row is gone: {text}"
        );
        assert!(
            !text.contains("Node session"),
            "child session is gone: {text}"
        );
        assert!(
            text.contains(&direct_title),
            "direct session remains: {text}"
        );
    }

    fn assert_sidebar_archive_swipe(row: usize) {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(650., 435.));
        let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH, viewport.height()));
        let render = |harness: &mut Harness, time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.advance_archive(ui.ctx(), art.scale);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar), |ui| {
                        harness.sidebar(ui, &art)
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let at_rest = render(&mut harness, 0., vec![]);
        let name = CHAT_NAMES[row];
        let y = at_rest
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == name => {
                    Some(text.visual_bounding_rect().center().y)
                }
                _ => None,
            })
            .expect("chat entry should be visible");
        let handle_for_row = |output: &egui::FullOutput| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh)
                    if mesh.texture_id == textures["chevrons-right"].id()
                        && mesh.calc_bounds().y_range().contains(y) =>
                {
                    assert!(shape.clip_rect.contains_rect(mesh.calc_bounds()));
                    Some(mesh.calc_bounds().center())
                }
                _ => None,
            })
        };
        assert_eq!(handle_for_row(&at_rest).is_some(), row == 3);
        let hovered = render(
            &mut harness,
            0.05,
            vec![egui::Event::PointerMoved(Pos2::new(sidebar.left() + 1., y))],
        );
        let handle = handle_for_row(&hovered).expect("hover should reveal the archive handle");
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let begin_gesture = |harness: &mut Harness, time| {
            render(harness, time, vec![egui::Event::PointerMoved(handle)]);
            render(harness, time + 0.01, vec![button(handle, true)]);
        };
        let click_only_selects = |harness: &Harness| {
            assert_eq!(harness.selected, row);
            assert_eq!(harness.selected_chats, vec![row]);
        };
        render(&mut harness, 0.1, vec![egui::Event::PointerGone]);
        begin_gesture(&mut harness, 0.15);
        render(&mut harness, 0.2, vec![button(handle, false)]);
        render(&mut harness, 0.45, vec![]);
        assert!(!harness.book.sessions[row].archived);
        click_only_selects(&harness);

        let left = handle - Vec2::new(ARCHIVE_DISTANCE + 32., 0.);
        begin_gesture(&mut harness, 0.5);
        render(&mut harness, 0.55, vec![egui::Event::PointerMoved(left)]);
        render(&mut harness, 0.6, vec![button(left, false)]);
        render(&mut harness, 0.85, vec![]);
        assert!(!harness.book.sessions[row].archived);
        click_only_selects(&harness);

        let assert_overflow = |output: &egui::FullOutput| {
            for icon in ["chevrons-right", "archive"] {
                let texture = textures[icon].id();
                assert!(
                    output.shapes.iter().any(|shape| {
                        matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == texture
                        && mesh.calc_bounds().center().y == handle.y
                        && mesh.calc_bounds().left() > sidebar.right()
                        && shape.clip_rect.contains_rect(mesh.calc_bounds())
                        && mesh.vertices.iter().all(|vertex| vertex.color.a() < 255))
                    }),
                    "{icon} should stay visible and fade over the conversation"
                );
            }
        };
        let destination = handle + Vec2::new(ARCHIVE_DISTANCE + 32., 0.);
        let drag_right = |harness: &mut Harness, time| {
            begin_gesture(harness, time);
            render(
                harness,
                time + 0.05,
                vec![egui::Event::PointerMoved(destination)],
            );
            let dragged = render(
                harness,
                time + 0.1,
                vec![egui::Event::PointerMoved(destination)],
            );
            assert_overflow(&dragged);
            assert!(!harness.book.sessions[row].archived);
            assert!(harness.archive_swipe.as_ref().is_some_and(|swipe| {
                swipe.target == ArchiveTarget::Sessions(vec![row])
                    && swipe.offset >= ARCHIVE_DISTANCE
            }));
            click_only_selects(harness);
        };
        drag_right(&mut harness, 0.9);
        render(
            &mut harness,
            1.,
            vec![egui::Event::Touch {
                device_id: egui::TouchDeviceId(0),
                id: egui::TouchId(0),
                phase: egui::TouchPhase::Cancel,
                pos: destination,
                force: None,
            }],
        );
        render(&mut harness, 1.05, vec![button(destination, false)]);
        render(&mut harness, 1.25, vec![]);
        assert!(!harness.book.sessions[row].archived);
        click_only_selects(&harness);

        drag_right(&mut harness, 1.3);
        render(&mut harness, 1.42, vec![button(destination, false)]);
        assert_overflow(&render(&mut harness, 1.48, vec![]));
        let after = render(&mut harness, 1.7, vec![]);
        assert!(harness.book.sessions[row].archived);
        assert_eq!(
            harness
                .book
                .sessions
                .iter()
                .filter(|session| session.archived)
                .count(),
            1
        );
        assert_ne!(harness.conversation_index(), row);
        assert!(!harness.selected_chats.contains(&row));
        assert!(!after.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == name)
        }));
        assert_eq!(harness.conversation_index(), if row == 0 { 1 } else { 0 });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sidebar_hint_matches_the_hover_strip_and_fades_to_the_right() {
        let ctx = egui::Context::default();
        let viewport = Rect::from_min_size(Pos2::new(30., 20.), Vec2::new(900., 500.));
        let strip = sidebar_trigger_rect(viewport);
        assert_eq!(strip.width(), f32::from(SIDEBAR_TRIGGER));
        let y = strip.center().y;
        for (x, hovered) in [
            (strip.left() - 1., false),
            (strip.left(), true),
            (strip.right() - 0.1, true),
            (strip.right(), false),
        ] {
            assert_eq!(
                sidebar_hover_target(viewport, Rect::NOTHING, Some(Pos2::new(x, y))),
                hovered
            );
        }
        let blue = Color32::from_rgba_unmultiplied(90, 190, 250, 160);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ui| {
                paint_edge_gradient(ui.painter(), strip, blue);
            },
        );
        output.textures_delta.clear();
        let mesh = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .expect("the hint is a continuous gradient mesh");
        assert_eq!(mesh.calc_bounds(), strip);
        for vertex in &mesh.vertices {
            assert_eq!(
                vertex.color,
                if vertex.pos.x == strip.left() {
                    blue
                } else {
                    Color32::TRANSPARENT
                }
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chat_buttons_clear_the_sidebar_trigger_even_at_narrow_widths() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        for (size, scale) in [(Vec2::new(950., 640.), 1.), (Vec2::new(390., 600.), 0.68)] {
            let viewport = Rect::from_min_size(Pos2::ZERO, size);
            let art = Art {
                origin: viewport.min,
                scale,
                font_scale: 1.,
                colors: Palette::new(false),
                textures: &textures,
            };
            let layout = WindowLayout::new(size / scale, 0., 160.);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    ..Default::default()
                },
                |ui| {
                    harness.chat(ui, &art, layout);
                },
            );
            output.textures_delta.clear();
            for (icon, in_composer) in [("crop", true), ("share", false)] {
                let texture = textures[icon].id();
                let left = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Mesh(mesh) if mesh.texture_id == texture => {
                            let rect = mesh.calc_bounds();
                            ((rect.center().y > size.y * 0.5) == in_composer).then_some(rect.left())
                        }
                        _ => None,
                    })
                    .reduce(f32::min)
                    .unwrap_or_else(|| panic!("{icon} is drawn in the expected region"));
                assert!(
                    left - 24. * scale * (1. - ICON_GLYPH_RATIO) / 2.
                        >= sidebar_trigger_rect(viewport).right() + 5.
                );
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hovered_sidebar_stays_open_beyond_the_edge_strip() {
        let viewport = Rect::from_min_size(Pos2::new(30., 20.), Vec2::new(900., 500.));
        let visible =
            Rect::from_min_size(viewport.min, Vec2::new(SIDEBAR_WIDTH, viewport.height()));
        let edge = Some(Pos2::new(32., 100.));
        let inside = Some(Pos2::new(150., 100.));
        assert!(sidebar_hover_target(viewport, Rect::NOTHING, edge));
        assert!(!sidebar_hover_target(viewport, Rect::NOTHING, inside));
        assert!(sidebar_hover_target(viewport, visible, inside));
        assert!(!sidebar_hover_target(
            viewport,
            visible,
            Some(Pos2::new(29., 100.))
        ));
        assert!(!sidebar_hover_target(
            viewport,
            visible,
            Some(Pos2::new(400., 100.))
        ));
    }

    /// The terminal content menu must consume the secondary click before
    /// egui_xterm sees it, stay open across frames (a one-frame popup cannot be
    /// clicked), and hand off to the per-pane connection dialog.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn terminal_content_menu_survives_frames_and_opens_settings() {
        let ctx = egui::Context::default();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let render = |harness: &mut Harness, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        render(&mut harness, vec![]);
        harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Terminal, bounds)
        );
        let tab_id = harness.panes.focused_id().expect("terminal tab is focused");
        render(&mut harness, vec![]);
        let pos = harness
            .terminal_pane_rects
            .iter()
            .find(|(id, _)| *id == tab_id)
            .map(|(_, rect)| rect.center())
            .expect("terminal body is drawn");
        let secondary = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut raw = egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![
                egui::Event::PointerMoved(pos),
                secondary(true),
                secondary(false),
            ],
            ..Default::default()
        };
        harness.capture_terminal_context_click(&mut raw);
        assert_eq!(harness.terminal_context_click, Some((tab_id, pos)));
        assert_eq!(
            raw.events.len(),
            1,
            "only the pointer move may reach egui_xterm"
        );

        let lang = harness.book.language;
        let label_of = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let settings_label = i18n::t(lang, Key::TerminalMenuSettings);
        // The popup spends its first frame measuring its size; the rows show up
        // on the next frame. What matters is that the menu survives the frame
        // that owned the click instead of being rebuilt for one frame only.
        render(&mut harness, raw.events);
        let second = render(&mut harness, vec![]);
        let row = label_of(&second, settings_label)
            .expect("the terminal menu is painted after the click frame");
        let third = render(&mut harness, vec![]);
        assert!(
            label_of(&third, settings_label).is_some(),
            "the terminal menu closed on the following frame"
        );

        let primary = |pressed| egui::Event::PointerButton {
            pos: row.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            &mut harness,
            vec![egui::Event::PointerMoved(row.center()), primary(true)],
        );
        render(&mut harness, vec![primary(false)]);
        assert_eq!(harness.terminal_settings, Some(tab_id));
        assert_eq!(harness.terminal_context_click, None);
        // Seed a remote draft so both targets show the gateway fields (on
        // native the default draft points at the local PTY).
        harness.terminal_drafts.insert(
            tab_id,
            terminal::Draft {
                remote: true,
                ..Default::default()
            },
        );

        let modal_frame = |harness: &mut Harness, events| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.terminal_settings_modal(ui, &art),
            );
            frame.textures_delta.clear();
            frame
        };
        let title = i18n::t(lang, Key::TerminalSettingsTitle);
        let mut modal = None;
        for _ in 0..3 {
            modal = Some(modal_frame(&mut harness, vec![]));
        }
        let modal = modal.expect("frames rendered");
        assert!(
            label_of(&modal, title).is_some(),
            "the connection dialog did not open"
        );

        // Edit the URL, cancel, and reopen: the draft is stored in the harness
        // and edited in place, so the next open must show the typed value.
        let hint = label_of(&modal, "wss://host/pty").expect("gateway URL field");
        let url_pos = hint.center();
        let click_at = |pos: Pos2, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        modal_frame(
            &mut harness,
            vec![egui::Event::PointerMoved(url_pos), click_at(url_pos, true)],
        );
        modal_frame(&mut harness, vec![click_at(url_pos, false)]);
        modal_frame(
            &mut harness,
            vec![egui::Event::Text("wss://example.test/pty".into())],
        );
        assert_eq!(
            harness.terminal_drafts[&tab_id].url, "wss://example.test/pty",
            "typing into the dialog must update the stored draft"
        );

        let latest = modal_frame(&mut harness, vec![]);
        let cancel =
            label_of(&latest, i18n::t(lang, Key::TerminalGatewayCancel)).expect("cancel button");
        let cancel_pos = cancel.center();
        modal_frame(
            &mut harness,
            vec![
                egui::Event::PointerMoved(cancel_pos),
                click_at(cancel_pos, true),
            ],
        );
        modal_frame(&mut harness, vec![click_at(cancel_pos, false)]);
        assert_eq!(harness.terminal_settings, None, "cancel closes the dialog");
        assert_eq!(
            harness.terminal_drafts[&tab_id].url, "wss://example.test/pty",
            "cancel keeps the draft for the next open"
        );

        harness.terminal_settings = Some(tab_id);
        let mut reopened = None;
        for _ in 0..3 {
            reopened = Some(modal_frame(&mut harness, vec![]));
        }
        let reopened = reopened.expect("frames rendered");
        assert!(
            label_of(&reopened, "wss://example.test/pty").is_some(),
            "reopening the dialog must restore the typed URL"
        );
    }

    /// The marquee offset comes from wall-clock time, so a hovered overflowing
    /// title only advances when the UI draws a frame. This guards the stationary-
    /// pointer bug: the sidebar must keep scheduling frames while it scrolls.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hovering_an_overflowing_session_title_keeps_requesting_frames() {
        let ctx = egui::Context::default();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 80.));
        let frame = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(120., 24.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let painter = ui.painter().with_clip_rect(frame);
                art.sidebar_row_title_marquee(
                    &painter,
                    ui.make_persistent_id("marquee-test"),
                    frame,
                    "a session title long enough to overflow the row",
                    true,
                    1.0,
                );
            },
        );
        output.textures_delta.clear();
        let delay = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(std::time::Duration::MAX, |viewport| viewport.repaint_delay);
        assert!(
            delay <= std::time::Duration::from_millis(16),
            "hovered marquee must keep scheduling frames, got {delay:?}"
        );
    }

    /// A fresh hover must restart the strip at its initial position; only a
    /// continued hover keeps advancing from the recorded start time.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn overflowing_titles_restart_the_marquee_on_each_hover() {
        let ctx = egui::Context::default();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 80.));
        let frame = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(120., 24.));
        let id = egui::Id::unique("marquee-restart-test");
        let render = |hovered: bool, time: f64| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    art.sidebar_row_title_marquee(
                        &ui.painter().with_clip_rect(frame),
                        id,
                        frame,
                        "a session title long enough to overflow the row",
                        hovered,
                        time,
                    );
                },
            );
            output.textures_delta.clear();
        };
        let start = || ctx.data(|data| data.get_temp::<f64>(id.with("marquee-start")));
        render(true, 1.0);
        assert_eq!(start(), Some(1.0));
        render(true, 1.5);
        assert_eq!(start(), Some(1.0), "continued hover keeps the same start");
        render(false, 1.8);
        assert_eq!(start(), None, "leaving the row clears the marquee start");
        render(true, 2.0);
        assert_eq!(start(), Some(2.0), "a new hover starts from offset zero");
    }

    /// The UI font setting is absolute: `roomy_style` still scales spacing with
    /// the window, but never the text, so narrowing the window must not shrink
    /// either the app type or the math cache's body size.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ui_font_size_ignores_the_window_scale() {
        let mut style = egui::Style::default();
        let font_scale = crate::theme::ui_font_scale(20.);
        crate::theme::text_styles(&mut style, font_scale);
        crate::roomy_style(&mut style, 0.68);
        assert_eq!(style.text_styles[&egui::TextStyle::Body].size, 20.);
        assert_eq!(style.text_styles[&egui::TextStyle::Button].size, 20.);
        assert_eq!(style.text_styles[&egui::TextStyle::Heading].size, 26.25);
        assert_eq!(style.text_styles[&egui::TextStyle::Small].size, 15.);
        assert_eq!(style.text_styles[&egui::TextStyle::Monospace].size, 17.5);
        assert!((style.spacing.item_spacing.x - 6.8).abs() < 1e-4);
        assert_eq!(answer_body_size(font_scale), 20.);
    }

    /// A collapsed sidebar must expose a semantic way to open it: agents and
    /// screen-reader users cannot hover the native trigger strip.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn collapsed_sidebar_exposes_an_accessible_open_button() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        harness.sidebar_pinned = false;
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let size = Vec2::new(950., 700.);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| harness.show_workspace(ui, &art, bounds, size),
        );
        output.textures_delta.clear();
        let update = output
            .platform_output
            .accesskit_update
            .expect("accesskit is enabled");
        let open = update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some("展开侧边栏"))
            .expect("collapsed sidebar has an accessible open button");
        assert_eq!(open.role(), egui::Role::Button);
        assert!(open.supports_action(egui::accesskit::Action::Click));
        let request = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: Id::unique("sidebar-open-a11y").accesskit_id(),
            data: None,
        });
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: vec![request],
                ..Default::default()
            },
            |ui| harness.show_workspace(ui, &art, bounds, size),
        );
        output.textures_delta.clear();
        assert!(
            harness.sidebar_pinned,
            "activating the open button pins the sidebar"
        );
    }

    /// The custom-painted sidebar and composer must be present in the
    /// AccessKit tree, not just visually drawn. This is the contract external
    /// agent tools rely on when they walk the AT-SPI / UI Automation tree.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn custom_sidebar_and_composer_reach_the_accesskit_tree() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
        let mut sidebar = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.sidebar(ui, &art),
        );
        sidebar.textures_delta.clear();
        let update = sidebar
            .platform_output
            .accesskit_update
            .expect("accesskit is enabled");
        let find = |label: &str| {
            update
                .nodes
                .iter()
                .map(|(_, node)| node)
                .find(|node| node.label() == Some(label) || node.value() == Some(label))
                .unwrap_or_else(|| panic!("missing accessibility node {label:?}"))
        };
        let workspace = find("Workspace");
        assert_eq!(workspace.role(), egui::Role::DisclosureTriangle);
        assert_eq!(workspace.is_expanded(), Some(true));
        assert!(workspace.supports_action(egui::accesskit::Action::Expand));
        assert!(workspace.supports_action(egui::accesskit::Action::Collapse));
        let chat = find("Chat");
        assert_eq!(chat.role(), egui::Role::DisclosureTriangle);
        let session = harness
            .book
            .sessions
            .iter()
            .find(|session| session.is_chat() && !session.archived)
            .expect("demo chat session");
        let row = find(&session.title);
        assert_eq!(row.role(), egui::Role::TreeItem);
        assert_eq!(row.level(), Some(1));

        let mut chat = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.chat(ui, &art, WindowLayout::new(screen.size(), 0., 0.)),
        );
        chat.textures_delta.clear();
        let update = chat
            .platform_output
            .accesskit_update
            .expect("accesskit is enabled");
        let composer = update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some("消息输入框"))
            .expect("composer text input is named");
        assert!(
            matches!(
                composer.role(),
                egui::Role::TextInput | egui::Role::MultilineTextInput
            ),
            "composer must be an editable text role"
        );
        assert!(
            composer.supports_action(egui::accesskit::Action::SetValue),
            "agents must be able to set the composer text"
        );
        let mute = update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some("切换会话提示音"))
            .expect("mute toggle is exposed");
        assert_eq!(mute.role(), egui::Role::CheckBox);
        assert_eq!(mute.toggled(), Some(egui::accesskit::Toggled::True));
        let send = update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| {
                node.role() == egui::Role::Button
                    && node.label().is_some_and(|label| label.starts_with("发送"))
            })
            .expect("send button is exposed");
        assert!(send.is_disabled(), "an empty draft cannot be sent");
    }

    /// The file tree comes from `egui_ltreeview`, which has no AccessKit rows.
    /// The overlay must expose roles/states and turn semantic requests into the
    /// same open/toggle actions as pointer clicks.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn file_tree_rows_expose_roles_states_and_semantic_actions() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let tree_id = Id::unique("a11y-file-tree-test");
        let rows = [
            A11yTreeRow {
                rect: Rect::from_min_size(Pos2::new(10., 10.), Vec2::new(300., 22.)),
                path: "src".into(),
                label: "src".into(),
                is_dir: true,
                open: false,
                depth: 0,
            },
            A11yTreeRow {
                rect: Rect::from_min_size(Pos2::new(10., 36.), Vec2::new(300., 22.)),
                path: "src/main.rs".into(),
                label: "main.rs".into(),
                is_dir: false,
                open: false,
                depth: 1,
            },
        ];
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480., 320.));
        let render = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    actions =
                        expose_file_tree_rows(ui, tree_id, &rows, |path| path == "src/main.rs");
                },
            );
            output.textures_delta.clear();
            (
                actions,
                output
                    .platform_output
                    .accesskit_update
                    .expect("accesskit is enabled"),
            )
        };
        let (_, update) = render(Vec::new());
        let node = |label: &str| {
            update
                .nodes
                .iter()
                .map(|(_, node)| node)
                .find(|node| node.label() == Some(label) || node.value() == Some(label))
                .unwrap_or_else(|| panic!("missing accessibility node {label:?}"))
        };
        let dir = node("src");
        assert_eq!(dir.role(), egui::Role::TreeItem);
        assert_eq!(dir.is_expanded(), Some(false));
        assert!(dir.supports_action(egui::accesskit::Action::Click));
        assert!(dir.supports_action(egui::accesskit::Action::Expand));
        assert!(dir.supports_action(egui::accesskit::Action::Collapse));
        let file = node("main.rs");
        assert_eq!(file.role(), egui::Role::TreeItem);
        assert_eq!(file.is_selected(), Some(true));
        assert_eq!(file.level(), Some(1));
        assert!(file.supports_action(egui::accesskit::Action::Click));
        let dir_target = tree_id.with(("a11y-file", "src")).accesskit_id();
        let file_target = tree_id.with(("a11y-file", "src/main.rs")).accesskit_id();
        let request = |action, target_node| {
            egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                action,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node,
                data: None,
            })
        };
        let (actions, _) = render(vec![
            request(egui::accesskit::Action::Click, file_target),
            request(egui::accesskit::Action::Expand, dir_target),
        ]);
        assert!(
            actions
                .iter()
                .any(|action| matches!(action, FileRowAction::Open(path) if path == "src/main.rs"))
        );
        assert!(
            actions.iter().any(
                |action| matches!(action, FileRowAction::SetOpen(path, true) if path == "src")
            )
        );
    }

    /// An external accessibility client closes tabs through egui_dock's close
    /// button, not through `harness_pane`. The saved layout must still match
    /// the dock after that action, and the tab must advertise the same stable
    /// pane id the model tool reports.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn accesskit_tab_close_updates_the_saved_pane_layout() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        harness.controls.show_more = false;
        let extra = harness
            .panes
            .open_tab_at(PaneContent::Usage, None)
            .expect("open usage tab");
        let conversation = harness
            .panes
            .tab_ids()
            .into_iter()
            .find(|id| harness.panes.content_of(*id) == Some(PaneContent::Conversation))
            .expect("conversation tab");
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
        let mut draw = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        let output = draw(Vec::new());
        let update = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit is enabled");
        let expected = format!("pane id={extra} view=usage");
        // egui_dock keys tab buttons by dock area, surface/node and tab index;
        // the usage tab was appended after the conversation tab.
        let dock_tab = Id::unique("egui_dock::DockArea")
            .with((egui_dock::SurfaceIndex::main(), "surface"))
            .with((egui_dock::NodeIndex::root(), "node"))
            .with((1usize, "tab"));
        let tab_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == dock_tab.accesskit_id())
            .map(|(_, node)| node)
            .expect("usage tab has an accessibility node");
        assert_eq!(tab_node.role(), egui::Role::Tab);
        assert_eq!(tab_node.description(), Some(expected.as_str()));
        let close = dock_tab.with("close-button");
        let close_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == close.accesskit_id())
            .map(|(_, node)| node)
            .expect("usage close button has an accessibility node");
        assert_eq!(close_node.role(), egui::Role::Button);
        assert_eq!(close_node.description(), Some(expected.as_str()));
        let request = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: close.accesskit_id(),
            data: None,
        });
        draw(vec![request]);
        assert!(!harness.panes.tab_ids().contains(&extra));
        let key = harness.layout_key(harness.selected).expect("layout key");
        let layout = harness
            .book
            .layouts
            .get(&key)
            .expect("layout saved after AccessKit close");
        fn collect(node: &crate::layout::LayoutNode, out: &mut Vec<u64>) {
            match node {
                crate::layout::LayoutNode::Leaf { tabs, .. } => {
                    out.extend(tabs.iter().map(|tab| tab.id));
                }
                crate::layout::LayoutNode::Split { first, second, .. } => {
                    collect(first, out);
                    collect(second, out);
                }
                crate::layout::LayoutNode::Unknown => {}
            }
        }
        let mut ids = Vec::new();
        if let Some(root) = &layout.root {
            collect(root, &mut ids);
        }
        assert!(ids.contains(&conversation));
        assert!(
            !ids.contains(&extra),
            "AccessKit close must update the saved layout: {ids:?}"
        );
    }

    /// Activating a tab through AccessKit must move focus and update the same
    /// active-tab data `harness_pane focus` records.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn accesskit_tab_activation_updates_the_saved_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        harness.controls.show_more = false;
        let extra = harness
            .panes
            .open_tab_at(PaneContent::Usage, None)
            .expect("open usage tab");
        let conversation = harness
            .panes
            .tab_ids()
            .into_iter()
            .find(|id| harness.panes.content_of(*id) == Some(PaneContent::Conversation))
            .expect("conversation tab");
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
        fn draw(
            ctx: &egui::Context,
            harness: &mut Harness,
            art: &Art<'_>,
            bounds: Rect,
            events: Vec<egui::Event>,
        ) {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, art, bounds),
            );
            output.textures_delta.clear();
        }
        draw(&ctx, &mut harness, &art, bounds, Vec::new());
        assert_eq!(harness.panes.focused_id(), Some(extra));
        let conversation_tab = Id::unique("egui_dock::DockArea")
            .with((egui_dock::SurfaceIndex::main(), "surface"))
            .with((egui_dock::NodeIndex::root(), "node"))
            .with((0usize, "tab"));
        draw(
            &ctx,
            &mut harness,
            &art,
            bounds,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: conversation_tab.accesskit_id(),
                    data: None,
                },
            )],
        );
        assert_eq!(harness.panes.focused_id(), Some(conversation));
        let key = harness.layout_key(harness.selected).expect("layout key");
        let layout = harness.book.layouts.get(&key).expect("saved layout");
        let active = match layout.root.as_ref().expect("layout root") {
            crate::layout::LayoutNode::Leaf { tabs, active } => tabs
                .get(*active)
                .map(|tab| tab.id)
                .expect("active tab index"),
            other => panic!("expected one leaf, got {other:?}"),
        };
        assert_eq!(active, conversation);
    }

    /// AccessKit splitter `SetValue` changes the dock fraction; the saved
    /// layout must record the same split that `harness_pane list` describes.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn accesskit_separator_set_value_updates_the_saved_layout() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        harness.controls.show_more = false;
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
        assert!(
            harness
                .panes
                .split_focused(Direction::Right, PaneContent::Usage, bounds)
        );
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        fn draw(
            ctx: &egui::Context,
            harness: &mut Harness,
            art: &Art<'_>,
            bounds: Rect,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, art, bounds),
            );
            output.textures_delta.clear();
            output
        }
        let output = draw(&ctx, &mut harness, &art, bounds, Vec::new());
        let update = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit is enabled");
        let splitter = update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == egui::Role::Splitter)
            .map(|(id, _)| *id)
            .expect("split separator has an accessibility node");
        draw(
            &ctx,
            &mut harness,
            &art,
            bounds,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::SetValue,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: splitter,
                    data: Some(egui::accesskit::ActionData::NumericValue(0.3)),
                },
            )],
        );
        let key = harness.layout_key(harness.selected).expect("layout key");
        let layout = harness.book.layouts.get(&key).expect("saved layout");
        match layout.root.as_ref().expect("layout root") {
            crate::layout::LayoutNode::Split { fraction, .. } => {
                assert!(
                    (fraction - 0.3).abs() < 0.05,
                    "AccessKit splitter value must reach Book.layouts: {fraction}"
                );
            }
            other => panic!("expected a split, got {other:?}"),
        }
    }

    /// Closing one of two tabs that show the same editor buffer must keep the
    /// buffer for the surviving tab, exactly like `harness_pane` close.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn accesskit_close_keeps_a_buffer_shown_by_another_tab() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut harness = Harness::new(&ctx);
        harness.controls.show_more = false;
        let path = PathBuf::from("a11y-shared-buffer.txt");
        harness.editor_docs.insert(
            path.clone(),
            Ok(editor::EditorDoc::new(&path, "shared".into())),
        );
        let first = harness
            .panes
            .open_tab_at(PaneContent::Editor(path.clone()), None)
            .expect("first editor tab");
        let second = harness
            .panes
            .open_tab_at(PaneContent::Editor(path.clone()), None)
            .expect("second editor tab");
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
        let mut draw = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| harness.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
        };
        draw(Vec::new());
        // Conversation is tab 0; the first editor tab is tab 1.
        let dock_tab = Id::unique("egui_dock::DockArea")
            .with((egui_dock::SurfaceIndex::main(), "surface"))
            .with((egui_dock::NodeIndex::root(), "node"))
            .with((1usize, "tab"));
        draw(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: dock_tab.with("close-button").accesskit_id(),
                data: None,
            },
        )]);
        let tabs = harness.panes.tab_ids();
        assert!(!tabs.contains(&first));
        assert!(tabs.contains(&second));
        assert!(
            harness.editor_docs.contains_key(&path),
            "the surviving tab still needs the shared editor buffer"
        );
    }
}
