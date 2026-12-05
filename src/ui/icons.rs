//! Lucide catalog and shared icon rendering for desktop and Web.

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
pub(crate) use lucide_static_svg::Icon;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};

const TILE: u32 = 96;
const GLYPH_EXTENT: f32 = 80.;
const STROKE: f32 = 8.;

const CONTROLS: &[(&str, Icon)] = &[
    ("archive", Icon::Archive),
    ("arrow-left", Icon::ArrowLeft),
    ("book-plus", Icon::BookPlus),
    ("file", Icon::FileText),
    ("file-text", Icon::FileText),
    ("git-branch", Icon::GitBranch),
    ("git-merge", Icon::GitMerge),
    ("arrow-up-circle", Icon::CircleArrowUp),
    ("bookmark", Icon::Bookmark),
    ("reasoning", Icon::BrainCircuit),
    ("chevron-down", Icon::ChevronDown),
    ("jump-follow", Icon::ChevronsDown),
    ("chevrons-down-up", Icon::ChevronsDownUp),
    ("chevrons-up-down", Icon::ChevronsUpDown),
    ("chevrons-right", Icon::ChevronsRight),
    ("columns", Icon::Columns2),
    ("rows", Icon::Rows2),
    ("crop", Icon::Crop),
    ("edit-3", Icon::PencilLine),
    ("eye-off", Icon::EyeOff),
    ("eye-off-alt", Icon::Eye),
    ("filter", Icon::Funnel),
    ("folder", Icon::Folder),
    ("globe", Icon::Globe),
    ("loader-circle", Icon::LoaderCircle),
    ("message-circle", Icon::MessageCircle),
    ("mic", Icon::Mic),
    ("minus", Icon::Minus),
    ("more-horizontal", Icon::Ellipsis),
    ("plus-circle", Icon::CirclePlus),
    ("rotate-cw", Icon::RotateCw),
    ("search", Icon::Search),
    ("share", Icon::Share2),
    ("sidebar-collapsed-chevron", Icon::ChevronRight),
    ("sliders-horizontal", Icon::SlidersHorizontal),
    ("sort", Icon::ListFilter),
    ("square", Icon::Square),
    ("sun", Icon::Moon),
    ("sun-alt", Icon::Sun),
    ("unlock", Icon::Lock),
    ("unlock-alt", Icon::LockOpen),
    ("volume-x", Icon::VolumeX),
    ("volume-x-alt", Icon::Volume2),
    ("wifi-off", Icon::WifiOff),
    ("window", Icon::Square),
    ("window-restore", Icon::Copy),
    #[cfg(not(target_arch = "wasm32"))]
    ("window-move", Icon::MoveIcon),
    ("x", Icon::X),
    ("x-square", Icon::SquareX),
];

pub(crate) fn controls(
    ctx: &Context,
    color: Color32,
) -> impl Iterator<Item = (&'static str, TextureHandle)> + '_ {
    CONTROLS
        .iter()
        .map(move |&(name, icon)| (name, texture(ctx, icon, color)))
}

/// Toasts can outlive a theme switch, so keep neutral masks and supply the
/// current theme colors at paint time instead of storing tinted textures per toast.
pub(crate) struct ToastTextures {
    info: TextureHandle,
    warning: TextureHandle,
    error: TextureHandle,
    success: TextureHandle,
    close: TextureHandle,
}

impl ToastTextures {
    pub(crate) fn new(ctx: &Context) -> Self {
        let mask = |icon| texture(ctx, icon, Color32::WHITE);
        Self {
            info: mask(Icon::Info),
            warning: mask(Icon::TriangleExclamationPoint),
            error: mask(Icon::CircleExclamationPoint),
            success: mask(Icon::CircleCheck),
            close: mask(Icon::X),
        }
    }

    pub(crate) fn show(&self, ctx: &Context, toasts: &mut egui_notify::Toasts) -> Option<u32> {
        use egui_notify::ToastLevel;
        let style = ctx.global_style();
        let visuals = &style.visuals;
        let foreground = visuals.widgets.noninteractive.fg_stroke.color;
        toasts.show(
            ctx,
            |level| match level {
                ToastLevel::Info => Some((self.info.id(), visuals.hyperlink_color)),
                ToastLevel::Warning => Some((self.warning.id(), visuals.warn_fg_color)),
                ToastLevel::Error => Some((self.error.id(), visuals.error_fg_color)),
                ToastLevel::Success => Some((self.success.id(), foreground)),
                ToastLevel::None => None,
            },
            (self.close.id(), foreground),
        )
    }
}

pub(crate) fn texture(ctx: &Context, icon: Icon, color: Color32) -> TextureHandle {
    load(ctx, icon.to_string(), &glyph(icon.svg_str(), color))
}

fn glyph(svg: &str, color: Color32) -> Pixmap {
    let mut pixmap = Pixmap::new(TILE, TILE).expect("small icon pixmap");
    paint_glyph(&mut pixmap, svg, color, [48., 48.], GLYPH_EXTENT, STROKE);
    pixmap
}

pub(crate) fn arrow_to(ctx: &Context, name: &str, target: Icon, color: Color32) -> TextureHandle {
    let mut pixmap = Pixmap::new(TILE, TILE).expect("small icon pixmap");
    paint_glyph(
        &mut pixmap,
        Icon::ArrowDown.svg_str(),
        color,
        [48., 25.],
        34.,
        STROKE,
    );
    paint_glyph(
        &mut pixmap,
        target.svg_str(),
        color,
        [48., 68.],
        34.,
        STROKE,
    );
    load(ctx, name, &pixmap)
}

fn paint_glyph(
    pixmap: &mut Pixmap,
    svg: &str,
    color: Color32,
    [x, y]: [f32; 2],
    extent: f32,
    stroke: f32,
) {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &options).expect("valid embedded control SVG");
    let bounds = tree
        .root()
        .abs_bounding_box()
        .expect("embedded icon has visible geometry");
    let scale = extent / bounds.width().max(bounds.height());
    // Compensate for the geometry scale so fitting each Lucide glyph keeps the same stroke.
    let svg = svg
        .replace(
            "stroke-width=\"2\"",
            &format!("stroke-width=\"{}\"", stroke / scale),
        )
        .replace(
            "currentColor",
            &format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        );
    let tree = usvg::Tree::from_str(&svg, &options).expect("valid normalized control SVG");
    let transform = Transform::from_row(
        scale,
        0.,
        0.,
        scale,
        x - (bounds.left() + bounds.width() / 2.) * scale,
        y - (bounds.top() + bounds.height() / 2.) * scale,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
}

fn load(ctx: &Context, name: impl Into<String>, pixmap: &Pixmap) -> TextureHandle {
    let size = [pixmap.width() as usize, pixmap.height() as usize];
    let image = ColorImage::from_rgba_premultiplied(size, pixmap.data());
    ctx.load_texture(name, image, TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lucide_control_renders_at_supersampled_size() {
        let ctx = Context::default();
        let icon = texture(&ctx, Icon::ChevronRight, Color32::BLACK);
        assert_eq!(icon.size(), [TILE as usize; 2]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lucide_shapes_with_different_bounds_keep_the_same_stroke() {
        let samples = [
            (Icon::Minus, 48, 0..TILE),
            (Icon::CircleArrowUp, 48, 0..20),
            (Icon::CirclePlus, 48, 0..20),
        ];
        for (icon, x, rows) in samples {
            let icon = glyph(icon.svg_str(), Color32::BLACK);
            let coverage: f32 = rows
                .map(|y| f32::from(icon.pixel(x, y).unwrap().alpha()) / 255.)
                .sum();
            assert!(
                (coverage - STROKE).abs() < 0.25,
                "unexpected stroke coverage: {coverage}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn catalog_glyphs_are_centered_and_clear_of_the_tile_edge() {
        for &(name, icon) in CONTROLS {
            let icon = glyph(icon.svg_str(), Color32::WHITE);
            let (mut left, mut top, mut right, mut bottom) = (TILE, TILE, 0, 0);
            for y in 0..TILE {
                for x in 0..TILE {
                    if icon.pixel(x, y).unwrap().alpha() > 64 {
                        left = left.min(x);
                        top = top.min(y);
                        right = right.max(x);
                        bottom = bottom.max(y);
                    }
                }
            }
            assert!(
                left > 0 && top > 0 && right < TILE - 1 && bottom < TILE - 1,
                "clipped {name}"
            );
            assert!(
                right.abs_diff(left).max(bottom.abs_diff(top)) >= 85,
                "too small: {name}"
            );
            assert!(
                (left + right).abs_diff(TILE - 1) <= 2,
                "x alignment: {name}"
            );
            assert!(
                (top + bottom).abs_diff(TILE - 1) <= 2,
                "y alignment: {name}"
            );
        }
    }
}
