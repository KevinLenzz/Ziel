mod a11y;
#[cfg(target_arch = "wasm32")]
mod a11y_web;
mod adapter;
mod adapter_editor;
mod adapter_ui;
mod agent_runtime;
mod ai_config;
mod app;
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

#[cfg(all(test, target_arch = "wasm32"))]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

#[cfg(test)]
mod layout_tests;
