//! Mermaid diagram rasterization.
//!
//! `mermaid-svg` turns Mermaid source into an SVG using pure Rust. Native builds
//! rasterize that SVG with `resvg` and system fonts; the Web build lets the
//! browser render the SVG (so it can use the browser's CJK font fallback) and
//! reads the pixels back.
//!
//! This keeps the useful parts of Ferrite's Mermaid integration — a per-source
//! cache, fit-to-pane scaling with a horizontal-scroll fallback, and an inline
//! error when parsing fails — while one SVG path covers every diagram kind the
//! parser supports. Ferrite itself paints its AST with egui primitives.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, OnceLock};

use eframe::egui::{
    self, ColorImage, Context, FontId, Rect, TextureHandle, TextureOptions, Ui, Vec2,
};
use mermaid_svg::Theme;

use crate::{
    Art, Palette,
    i18n::{self, Key, Lang},
    text_overlay,
};

/// Below this fit factor the labels stop being legible, so the diagram keeps
/// its natural size inside a horizontal scroll area instead.
const MIN_FIT_SCALE: f32 = 0.3;

/// What the caller should do with the fenced block after [`MermaidCache::show`].
pub(crate) enum ShowOutcome {
    /// A texture was drawn this frame.
    Rendered,
    /// Rasterization is still running; a placeholder was drawn.
    Pending,
    /// The source could not be rendered; an error label was drawn.
    Failed,
}

/// Why a diagram could not be rendered. Detail strings come from the parser; the
/// surrounding text is localized when the error is shown.
enum Failure {
    Parse(String),
    #[cfg(not(target_arch = "wasm32"))]
    Svg(String),
    #[cfg(not(target_arch = "wasm32"))]
    Allocate,
    #[cfg(target_arch = "wasm32")]
    Browser,
    #[cfg(target_arch = "wasm32")]
    Image,
    #[cfg(target_arch = "wasm32")]
    Canvas,
    #[cfg(target_arch = "wasm32")]
    CanvasRead,
    Interrupted,
}

impl Failure {
    fn text(&self, lang: Lang) -> String {
        match self {
            Self::Parse(error) => {
                format!("{}{error}", i18n::t(lang, Key::MermaidParseFailed))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Svg(error) => format!("{}{error}", i18n::t(lang, Key::MermaidSvgFailed)),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Allocate => i18n::t(lang, Key::MermaidImageAllocFailed).into(),
            #[cfg(target_arch = "wasm32")]
            Self::Browser => i18n::t(lang, Key::MermaidBrowserUnavailable).into(),
            #[cfg(target_arch = "wasm32")]
            Self::Image => i18n::t(lang, Key::MermaidImageFailed).into(),
            #[cfg(target_arch = "wasm32")]
            Self::Canvas => i18n::t(lang, Key::MermaidCanvasFailed).into(),
            #[cfg(target_arch = "wasm32")]
            Self::CanvasRead => i18n::t(lang, Key::MermaidCanvasReadFailed).into(),
            Self::Interrupted => i18n::t(lang, Key::MermaidInterrupted).into(),
        }
    }
}

/// Rendered diagram pixels plus the logical size to display them at.
struct Raster {
    image: ColorImage,
    size: Vec2,
}

/// One visible label extracted from the rendered SVG.
#[derive(Clone, Debug)]
struct DiagramLabel {
    text: String,
    x: f32,
    y: f32,
    font_size: f32,
    anchor: Anchor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    Start,
    Middle,
    End,
}

/// One cached diagram: either a texture or a stable error.
enum Entry {
    Ready {
        texture: TextureHandle,
        size: Vec2,
        labels: Vec<DiagramLabel>,
    },
    Failed(Failure),
}

pub(crate) struct MermaidCache {
    entries: HashMap<u64, Entry>,
    pending: HashMap<u64, PendingDiagram>,
    warm: VecDeque<WarmDiagram>,
    warm_keys: HashSet<u64>,
    /// Every source ever seen, used to pre-render the same diagrams for a new
    /// app theme while the reader is still in “More”.
    sources: HashSet<String>,
    /// Native tests keep the deterministic inline raster path.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    synchronous: bool,
}

// Tests need the native path to stay synchronous; production defaults to the
// background renderer, so the cfg-specific default is intentional.
#[allow(clippy::derivable_impls)]
impl Default for MermaidCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            pending: HashMap::new(),
            warm: VecDeque::new(),
            warm_keys: HashSet::new(),
            sources: HashSet::new(),
            #[cfg(all(test, not(target_arch = "wasm32")))]
            synchronous: true,
        }
    }
}

struct PendingDiagram {
    receiver: std::sync::mpsc::Receiver<Result<Raster, Failure>>,
    labels: Vec<DiagramLabel>,
}

struct WarmDiagram {
    key: u64,
    source: String,
    theme: Theme,
}

impl MermaidCache {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn asynchronous() -> Self {
        Self {
            entries: HashMap::new(),
            pending: HashMap::new(),
            warm: VecDeque::new(),
            warm_keys: HashSet::new(),
            sources: HashSet::new(),
            synchronous: false,
        }
    }

    /// Draws the diagram, or an explicit error when it cannot be parsed/rendered.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        art: &Art<'_>,
        lang: Lang,
        source: &str,
    ) -> ShowOutcome {
        let key = cache_key(source, art);
        self.sources.insert(source.to_owned());
        self.poll_key(ui.ctx(), key);
        if !self.entries.contains_key(&key) && !self.pending.contains_key(&key) {
            if let Some(index) = self.warm.iter().position(|job| job.key == key) {
                if let Some(job) = self.warm.remove(index) {
                    self.warm_keys.remove(&key);
                    self.start(ui.ctx(), job.key, &job.source, job.theme);
                }
            } else {
                self.start(ui.ctx(), key, source, theme(art));
            }
        }

        match self.entries.get(&key) {
            Some(Entry::Ready {
                texture,
                size,
                labels,
            }) => {
                draw(ui, key, texture, *size, labels);
                ShowOutcome::Rendered
            }
            Some(Entry::Failed(failure)) => {
                ui.colored_label(ui.visuals().error_fg_color, failure.text(lang));
                ShowOutcome::Failed
            }
            None => {
                ui.weak(i18n::t(lang, Key::MermaidRendering));
                ui.ctx().request_repaint();
                ShowOutcome::Pending
            }
        }
    }

    /// Uploads finished diagrams and starts queued warm renders. Native resvg
    /// work never runs inside the frame that draws the chat.
    pub(crate) fn pump(&mut self, ctx: &Context) {
        let keys: Vec<u64> = self.pending.keys().copied().collect();
        for key in keys {
            self.poll_key(ctx, key);
        }
        let limit = if cfg!(target_arch = "wasm32") { 4 } else { 2 };
        while self.pending.len() < limit {
            let Some(job) = self.warm.pop_front() else {
                break;
            };
            self.warm_keys.remove(&job.key);
            if self.entries.contains_key(&job.key) || self.pending.contains_key(&job.key) {
                continue;
            }
            self.start(ctx, job.key, &job.source, job.theme);
        }
        if !self.pending.is_empty() || !self.warm.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// Queues a diagram that is not on screen yet (startup or theme warm-up).
    pub(crate) fn prefetch(&mut self, ctx: &Context, art: &Art<'_>, source: &str) {
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if self.synchronous {
            return;
        }
        self.sources.insert(source.to_owned());
        let key = cache_key(source, art);
        if self.entries.contains_key(&key)
            || self.pending.contains_key(&key)
            || self.warm_keys.contains(&key)
        {
            return;
        }
        self.queue_warm(WarmDiagram {
            key,
            source: source.to_owned(),
            theme: theme(art),
        });
        ctx.request_repaint();
    }

    /// Re-queues every known diagram for a new palette. Called from “More” so
    /// the diagrams are ready before the reader returns to the chat.
    pub(crate) fn retheme(&mut self, ctx: &Context, colors: Palette, scale: f32) {
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if self.synchronous {
            return;
        }
        self.warm.clear();
        self.warm_keys.clear();
        let theme = theme_from(colors, scale);
        let sources: Vec<String> = self.sources.iter().cloned().collect();
        for source in sources {
            let key = cache_key_parts(&source, scale, colors);
            if self.entries.contains_key(&key) || self.pending.contains_key(&key) {
                continue;
            }
            self.queue_warm(WarmDiagram {
                key,
                source: source.clone(),
                theme: theme.clone(),
            });
        }
        ctx.request_repaint();
    }

    fn queue_warm(&mut self, job: WarmDiagram) {
        if self.warm.len() >= 256 {
            self.warm.clear();
            self.warm_keys.clear();
        }
        self.warm_keys.insert(job.key);
        self.warm.push_back(job);
    }

    fn start(&mut self, ctx: &Context, key: u64, source: &str, theme: Theme) {
        if self.entries.len() > 64 {
            self.entries.clear();
            self.pending.clear();
            self.warm.clear();
            self.warm_keys.clear();
        }
        self.sources.insert(source.to_owned());
        let svg = match mermaid_svg::render_with(source, &theme) {
            Ok(svg) => svg,
            Err(error) => {
                self.entries
                    .insert(key, Entry::Failed(Failure::Parse(error.to_string())));
                return;
            }
        };
        let labels = diagram_labels(&svg);
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if self.synchronous {
            match raster_native(&svg) {
                Ok(raster) => self.insert(ctx, key, raster, labels),
                Err(failure) => {
                    self.entries.insert(key, Entry::Failed(failure));
                }
            }
            return;
        }
        let receiver = start_raster(ctx, svg);
        self.pending
            .insert(key, PendingDiagram { receiver, labels });
    }

    fn insert(&mut self, ctx: &Context, key: u64, raster: Raster, labels: Vec<DiagramLabel>) {
        let texture = ctx.load_texture(
            format!("mermaid-{key}"),
            raster.image,
            TextureOptions::LINEAR,
        );
        self.entries.insert(
            key,
            Entry::Ready {
                texture,
                size: raster.size,
                labels,
            },
        );
    }

    fn poll_key(&mut self, ctx: &Context, key: u64) {
        let Some(PendingDiagram { receiver, labels }) = self.pending.remove(&key) else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(raster)) => {
                self.insert(ctx, key, raster, labels);
                ctx.request_repaint();
            }
            Ok(Err(failure)) => {
                self.entries.insert(key, Entry::Failed(failure));
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.pending
                    .insert(key, PendingDiagram { receiver, labels });
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.entries
                    .insert(key, Entry::Failed(Failure::Interrupted));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn system_fonts() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    Arc::clone(FONTS.get_or_init(|| {
        let mut database = resvg::usvg::fontdb::Database::new();
        database.load_system_fonts();
        if let Some((path, _)) = crate::system_chinese_font() {
            // System enumeration does not always register the CJK face under
            // the family the diagram theme asks for; load it explicitly.
            let _ = database.load_font_file(path);
        }
        Arc::new(database)
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn start_raster(_ctx: &Context, svg: String) -> std::sync::mpsc::Receiver<Result<Raster, Failure>> {
    let (send, receive) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("ziel-mermaid".into())
        .spawn(move || {
            let _ = send.send(raster_native(&svg));
        });
    receive
}

#[cfg(target_arch = "wasm32")]
fn start_raster(ctx: &Context, svg: String) -> std::sync::mpsc::Receiver<Result<Raster, Failure>> {
    wasm::start(ctx, svg)
}

fn draw(ui: &mut Ui, key: u64, texture: &TextureHandle, size: Vec2, labels: &[DiagramLabel]) {
    let available = ui.available_width().max(1.);
    let fit = (available / size.x.max(1.)).min(1.0);
    if fit < MIN_FIT_SCALE {
        // A diagram this wide is unreadable when squeezed; let the reader pan
        // instead of shrinking it into a blur.
        egui::ScrollArea::horizontal()
            .id_salt(("mermaid-scroll", key))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let response = ui.add(egui::Image::new((texture.id(), size)));
                overlay_labels(ui, response.rect, labels, 1.0);
            });
    } else {
        let response = ui.add(egui::Image::new((texture.id(), size * fit)));
        overlay_labels(ui, response.rect, labels, fit);
    }
}

/// Puts each SVG text label under the raster as invisible selectable text, so
/// a drag that crosses the diagram selects the labels it passes over.
fn overlay_labels(ui: &mut Ui, image: Rect, labels: &[DiagramLabel], scale: f32) {
    for label in labels {
        let font_size = (label.font_size * scale).max(5.0);
        let galley =
            text_overlay::transparent_galley(ui, &label.text, FontId::proportional(font_size));
        let x = image.left() + label.x * scale;
        let baseline = image.top() + label.y * scale;
        let y = baseline - font_size * 0.82;
        let pos = match label.anchor {
            Anchor::Start => egui::pos2(x, y),
            Anchor::Middle => egui::pos2(x - galley.size().x / 2.0, y),
            Anchor::End => egui::pos2(x - galley.size().x, y),
        };
        let hit = Rect::from_min_size(pos, galley.size()).expand(font_size * 0.35 + 2.0);
        if !image.intersects(hit) {
            continue;
        }
        let highlight = Rect::from_min_size(pos, galley.size()).expand(2.0);
        text_overlay::overlay_galley(
            ui,
            hit,
            highlight,
            text_overlay::SelectionVisual::Glyphs,
            pos,
            galley,
        );
    }
}

/// Extracts the visible `<text>` labels from the generated SVG. Coordinates are
/// SVG user units; the caller scales them with the displayed image.
fn diagram_labels(svg: &str) -> Vec<DiagramLabel> {
    let Ok(document) = roxmltree::Document::parse(svg) else {
        return Vec::new();
    };
    let mut labels = Vec::new();
    for node in document
        .descendants()
        .filter(|node| node.has_tag_name("text"))
    {
        let text = collect_text(node);
        if text.is_empty() {
            continue;
        }
        let (dx, dy) = transform_offset(node);
        let x = attr_number(node, "x").unwrap_or(0.0) + dx;
        let y = attr_number(node, "y").unwrap_or(0.0) + dy;
        let anchor = match node.attribute("text-anchor") {
            Some("middle") => Anchor::Middle,
            Some("end") => Anchor::End,
            _ => Anchor::Start,
        };
        labels.push(DiagramLabel {
            text,
            x,
            y,
            font_size: inherited_font_size(node),
            anchor,
        });
    }
    labels.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    labels
}

fn collect_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut parts = Vec::new();
    for text in node.descendants().filter(|child| child.is_text()) {
        let Some(text) = text.text() else {
            continue;
        };
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            parts.push(collapsed);
        }
    }
    parts.join(" ")
}

fn inherited_font_size(node: roxmltree::Node<'_, '_>) -> f32 {
    let mut current = Some(node);
    while let Some(node) = current {
        if let Some(size) = attr_number(node, "font-size") {
            return size.max(1.0);
        }
        current = node.parent();
    }
    14.0
}

fn attr_number(node: roxmltree::Node<'_, '_>, name: &str) -> Option<f32> {
    node.attribute(name)?
        .trim()
        .trim_end_matches("px")
        .parse()
        .ok()
}

/// Accumulates translations from `<g transform>` ancestors. Rotations are
/// ignored; the labels are still selectable at their untransformed anchor.
fn transform_offset(node: roxmltree::Node<'_, '_>) -> (f32, f32) {
    let mut dx = 0.0;
    let mut dy = 0.0;
    for ancestor in node.ancestors().filter(|node| node.is_element()) {
        let Some(transform) = ancestor.attribute("transform") else {
            continue;
        };
        let mut rest = transform;
        while let Some(open) = rest.find('(') {
            let Some(close) = rest[open..].find(')').map(|index| index + open) else {
                break;
            };
            let name = rest[..open].trim_end();
            let args: Vec<f32> = rest[open + 1..close]
                .split(|ch: char| ch == ',' || ch.is_whitespace())
                .filter_map(|value| value.parse().ok())
                .collect();
            if name.ends_with("translate") {
                dx += args.first().copied().unwrap_or(0.0);
                dy += args.get(1).copied().unwrap_or(0.0);
            } else if name.ends_with("matrix") && args.len() >= 6 {
                dx += args[4];
                dy += args[5];
            }
            rest = &rest[close + 1..];
        }
    }
    (dx, dy)
}

/// Mermaid theme tied to the app palette and current light/dark mode.
fn theme(art: &Art<'_>) -> Theme {
    theme_from(art.colors, art.scale)
}

fn theme_from(colors: Palette, scale: f32) -> Theme {
    let dark = colors.ink.r() > 128;
    let mut theme = if dark {
        Theme::dark()
    } else {
        Theme::default_theme()
    };
    let hex = |color: eframe::egui::Color32| {
        format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
    };
    theme.fg = hex(colors.ink).into();
    theme.fg_muted = hex(colors.muted).into();
    theme.bg = hex(colors.paper).into();
    theme.actor_fill = hex(colors.sidebar).into();
    theme.actor_stroke = hex(colors.ink).into();
    theme.lifeline = hex(colors.muted).into();
    theme.arrow_stroke = hex(colors.ink).into();
    theme.note_fill = hex(colors.sidebar).into();
    theme.note_stroke = hex(colors.divider).into();
    theme.activation_fill = hex(colors.sidebar).into();
    theme.activation_stroke = hex(colors.ink).into();
    theme.frame_label_fill = hex(colors.sidebar).into();
    theme.title_color = Some(hex(colors.ink).into());
    theme.flow_node_fill = hex(colors.sidebar).into();
    theme.flow_node_stroke = hex(colors.ink).into();
    theme.flow_edge_stroke = hex(colors.ink).into();
    theme.flow_label_bg = hex(colors.paper).into();
    theme.flow_cluster_fill = hex(colors.sidebar).into();
    theme.flow_cluster_stroke = hex(colors.divider).into();
    theme.font_family = "Microsoft YaHei, Noto Sans CJK SC, Noto Sans SC, sans-serif".into();
    theme.font_size = f64::from(14. * scale);
    theme.responsive = false;
    theme
}

fn cache_key(source: &str, art: &Art<'_>) -> u64 {
    cache_key_parts(source, art.scale, art.colors)
}

fn cache_key_parts(source: &str, scale: f32, colors: Palette) -> u64 {
    let mut hasher = DefaultHasher::new();
    "mermaid-v1".hash(&mut hasher);
    source.hash(&mut hasher);
    source.len().hash(&mut hasher);
    scale.to_bits().hash(&mut hasher);
    for color in [
        colors.paper,
        colors.sidebar,
        colors.ink,
        colors.muted,
        colors.divider,
    ] {
        color.r().hash(&mut hasher);
        color.g().hash(&mut hasher);
        color.b().hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(not(target_arch = "wasm32"))]
fn raster_native(svg: &str) -> Result<Raster, Failure> {
    let options = resvg::usvg::Options {
        fontdb: system_fonts(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &options)
        .map_err(|error| Failure::Svg(error.to_string()))?;
    let logical = tree.size();
    let width = logical.width().max(1.);
    let height = logical.height().max(1.);
    let scale = 2.0_f32.min(4096.0 / width).min(4096.0 / height).max(0.1);
    let pixel_width = (width * scale).ceil() as u32;
    let pixel_height = (height * scale).ceil() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_width.max(1), pixel_height.max(1))
        .ok_or(Failure::Allocate)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let image = ColorImage::from_rgba_premultiplied(
        [pixel_width as usize, pixel_height as usize],
        pixmap.data(),
    );
    Ok(Raster {
        image,
        size: Vec2::new(width, height),
    })
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;
    use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement};

    pub(crate) fn start(
        ctx: &eframe::egui::Context,
        svg: String,
    ) -> std::sync::mpsc::Receiver<Result<Raster, Failure>> {
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            let _ = send.send(Err(Failure::Browser));
            return receive;
        };
        let image = match HtmlImageElement::new() {
            Ok(image) => image,
            Err(_) => {
                let _ = send.send(Err(Failure::Image));
                return receive;
            }
        };
        let encoded = js_sys::encode_uri_component(&svg)
            .as_string()
            .unwrap_or_default();
        let url = format!("data:image/svg+xml;charset=utf-8,{encoded}");

        let onload_image = image.clone();
        let onload_document = document.clone();
        let onload_send = send.clone();
        let onload_ctx = ctx.clone();
        let onload = Closure::once(move || {
            let width = onload_image.natural_width().max(1);
            let height = onload_image.natural_height().max(1);
            let result = draw(&onload_document, &onload_image, width, height);
            let _ = onload_send.send(result);
            onload_ctx.request_repaint();
        });
        image.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();

        let error_send = send.clone();
        let error_ctx = ctx.clone();
        let onerror = Closure::once(move || {
            let _ = error_send.send(Err(Failure::Image));
            error_ctx.request_repaint();
        });
        image.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        onerror.forget();
        image.set_src(&url);
        receive
    }

    fn draw(
        document: &web_sys::Document,
        image: &HtmlImageElement,
        width: u32,
        height: u32,
    ) -> Result<Raster, Failure> {
        let canvas = document
            .create_element("canvas")
            .map_err(|_| Failure::Canvas)?
            .dyn_into::<HtmlCanvasElement>()
            .map_err(|_| Failure::Canvas)?;
        canvas.set_width(width);
        canvas.set_height(height);
        let context = canvas
            .get_context("2d")
            .map_err(|_| Failure::Canvas)?
            .ok_or(Failure::Canvas)?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| Failure::Canvas)?;
        context
            .draw_image_with_html_image_element(image, 0., 0.)
            .map_err(|_| Failure::CanvasRead)?;
        let data = context
            .get_image_data(0., 0., f64::from(width), f64::from(height))
            .map_err(|_| Failure::CanvasRead)?;
        let bytes = data.data();
        let image =
            ColorImage::from_rgba_unmultiplied([width as usize, height as usize], bytes.as_slice());
        Ok(Raster {
            image,
            size: Vec2::new(width as f32, height as f32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn flowchart_renders_svg_with_cjk_labels() {
        let source = "flowchart TD\n    A[用户输入] --> B{包含 Mermaid?}\n    B -->|是| C[渲染图表]\n    B -->|否| D[普通 Markdown]\n";
        let svg = mermaid_svg::render_with(source, &Theme::default_theme())
            .expect("sample flowchart parses");
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("用户输入"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn svg_labels_are_extracted_for_selection() {
        let source = "flowchart TD\n    A[Alpha] --> B[First<br/>Second]\n";
        let svg = mermaid_svg::render_with(source, &Theme::default_theme())
            .expect("sample flowchart parses");
        let labels = diagram_labels(&svg);
        assert!(
            labels.iter().any(|label| label.text == "Alpha"),
            "missing Alpha: {labels:?}"
        );
        assert!(
            labels.iter().any(|label| label.text == "First Second"),
            "missing multi-line label: {labels:?}"
        );
        assert!(labels.iter().all(|label| label.font_size >= 1.0));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dragging_across_a_diagram_copies_its_labels() {
        use crate::{Palette, load_art};

        let ctx = egui::Context::default();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut cache = MermaidCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 240.));
        let selection = std::cell::Cell::new(egui::Color32::TRANSPARENT);
        let mut render = |events, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    selection.set(ui.visuals().selection.bg_fill);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("before");
                        cache.show(ui, &art, Lang::Zh, "flowchart TD\nA[Alpha]");
                        ui.label("after");
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(vec![], 0.0);
        let text_rect = |text: &str| {
            first.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let before = text_rect("before").expect("before label");
        let alpha = text_rect("Alpha").expect("diagram label overlay");
        let after = text_rect("after").expect("after label");
        let start = before.left_center() + egui::vec2(1.0, 0.0);
        let end = after.right_center() - egui::vec2(1.0, 0.0);
        let press = egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        let release = egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(start), press], 1.0);
        render(vec![egui::Event::PointerMoved(alpha.center())], 1.1);
        render(vec![egui::Event::PointerMoved(end)], 1.2);
        let released = render(vec![release], 1.3);
        let selection = selection.get();
        let selected_bounds = |output: &egui::FullOutput| -> Option<Rect> {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Alpha" => {
                    let mut found = false;
                    let mut min = egui::pos2(f32::INFINITY, f32::INFINITY);
                    let mut max = egui::pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
                    for row in &text.galley.rows {
                        for vertex in &row.visuals.mesh.vertices {
                            if vertex.color == selection {
                                found = true;
                                let position = text.pos + row.pos.to_vec2() + vertex.pos.to_vec2();
                                min = egui::pos2(min.x.min(position.x), min.y.min(position.y));
                                max = egui::pos2(max.x.max(position.x), max.y.max(position.y));
                            }
                        }
                    }
                    found.then_some(Rect::from_min_max(min, max))
                }
                _ => None,
            })
        };
        let selected = selected_bounds(&released).expect("character selection mesh");
        assert!(
            selected.intersects(alpha),
            "the character selection must sit on the label: {selected:?} vs {alpha:?}"
        );
        assert!(
            selected.width() < alpha.width() + 6.0,
            "selection is per character, not the padded hit rect: {selected:?} vs {alpha:?}"
        );
        let copied = render(vec![egui::Event::Copy], 1.4)
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("copy command");
        assert!(
            copied.contains("before"),
            "missing leading text: {copied:?}"
        );
        assert!(
            copied.contains("Alpha"),
            "missing diagram label: {copied:?}"
        );
        assert!(
            copied.contains("after"),
            "missing trailing text: {copied:?}"
        );

        // A partial drag must highlight only the characters it selected.
        let clear = egui::pos2(700., 200.);
        let click = |position, pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            vec![egui::Event::PointerMoved(clear), click(clear, true)],
            1.5,
        );
        render(vec![click(clear, false)], 1.6);
        let partial_start = alpha.left_center() + egui::vec2(1.0, 0.0);
        let partial_end = alpha.center();
        render(
            vec![
                egui::Event::PointerMoved(partial_start),
                click(partial_start, true),
            ],
            1.7,
        );
        render(vec![egui::Event::PointerMoved(partial_end)], 1.8);
        let partial_output = render(vec![click(partial_end, false)], 1.9);
        let partial = selected_bounds(&partial_output).expect("partial character selection mesh");
        assert!(
            partial.width() < alpha.width() * 0.8,
            "only the selected characters get a background: {partial:?} vs {alpha:?}"
        );

        // A plain click creates a caret, not a full-label wash.
        render(
            vec![egui::Event::PointerMoved(clear), click(clear, true)],
            2.0,
        );
        render(vec![click(clear, false)], 2.1);
        render(
            vec![
                egui::Event::PointerMoved(alpha.center()),
                click(alpha.center(), true),
            ],
            2.2,
        );
        let clicked = render(vec![click(alpha.center(), false)], 2.3);
        assert!(
            selected_bounds(&clicked).is_none(),
            "a click must not paint a background over the whole label"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_background_render_becomes_ready_when_pumped() {
        let ctx = egui::Context::default();
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut cache = MermaidCache::asynchronous();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420., 260.));
        let source = "flowchart TD\nA[Alpha] --> B[Beta]";
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                assert!(matches!(
                    cache.show(ui, &art, Lang::Zh, source),
                    ShowOutcome::Pending
                ));
            },
        );
        output.textures_delta.clear();
        assert_eq!(cache.pending.len(), 1);
        for _ in 0..1200 {
            cache.pump(&ctx);
            if cache.pending.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            cache
                .entries
                .values()
                .any(|entry| matches!(entry, Entry::Ready { .. })),
            "the background Mermaid render never produced a texture"
        );
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.1),
                ..Default::default()
            },
            |ui| {
                assert!(matches!(
                    cache.show(ui, &art, Lang::Zh, source),
                    ShowOutcome::Rendered
                ));
            },
        );
        output.textures_delta.clear();
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_source_is_an_error_instead_of_a_panic() {
        assert!(
            mermaid_svg::render_with("flowchart TD\n  A[unterminated", &Theme::dark()).is_err()
        );
    }
}
