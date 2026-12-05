use super::*;

pub(super) fn paint_inline(
    ui: &mut Ui,
    image: &MathImage,
    tex: &str,
    font_size: f32,
    suppress_selection: bool,
) {
    let size = egui::vec2(image.width.max(1.0), image.height.max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = paint(ui, rect, image);
    if !suppress_selection {
        overlay_math(ui, rect, image, tex, true, font_size);
    }
}

pub(super) fn paint_display(
    ui: &mut Ui,
    image: &MathImage,
    tex: &str,
    font_size: f32,
    suppress_selection: bool,
) {
    // Break out of the paragraph row first; a display formula owns a full line.
    ui.end_row();
    let available = ui.available_width().max(1.0);
    let scale = (available / image.width.max(1.0)).min(1.0);
    let size = egui::vec2(image.width * scale, image.height * scale);
    ui.allocate_ui_with_layout(
        egui::vec2(available, size.y),
        Layout::top_down(Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let rect = paint(ui, rect, image);
            if !suppress_selection {
                overlay_math(ui, rect, image, tex, false, font_size);
            }
        },
    );
    ui.end_row();
}

pub(super) fn paint_pending_inline(ui: &mut Ui, size: egui::Vec2, muted: Color32) {
    let size = egui::vec2(size.x.max(1.0), size.y.max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    placeholder(ui, rect, muted);
}

pub(super) fn paint_pending_display(ui: &mut Ui, size: egui::Vec2, muted: Color32) {
    ui.end_row();
    let available = ui.available_width().max(1.0);
    let scale = (available / size.x.max(1.0)).min(1.0);
    let size = egui::vec2(size.x * scale, size.y * scale);
    ui.allocate_ui_with_layout(
        egui::vec2(available, size.y),
        Layout::top_down(Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            placeholder(ui, rect, muted);
        },
    );
    ui.end_row();
}

/// A formula keeps its exact slot while the background pass finishes, so the
/// surrounding Markdown never reflows when the texture arrives.
fn placeholder(ui: &Ui, rect: Rect, muted: Color32) {
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(2),
        muted.gamma_multiply(0.12),
    );
    ui.ctx().request_repaint();
}

/// Puts the original LaTeX (with delimiters) under the formula image as
/// invisible selectable text. A drag from surrounding Markdown text into the
/// formula therefore copies `$...$` in place, while the visible wash is
/// restricted to the glyph cells the pointer crossed.
fn overlay_math(
    ui: &mut Ui,
    rect: Rect,
    image: &MathImage,
    tex: &str,
    inline: bool,
    font_size: f32,
) {
    let text = if inline {
        format!("${tex}$")
    } else {
        format!("$${tex}$$")
    };
    let mut source_size = (font_size * 0.75).clamp(8.0, 14.0);
    let mut galley =
        text_overlay::transparent_galley(ui, &text, egui::FontId::proportional(source_size));
    if rect.width() > 1.0 && galley.size().x > rect.width() {
        source_size = (source_size * rect.width() / galley.size().x).clamp(5.0, source_size);
        galley =
            text_overlay::transparent_galley(ui, &text, egui::FontId::proportional(source_size));
    }
    let pos = if inline {
        rect.left_top()
    } else {
        egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top())
    };
    let scale = if image.width > 1.0 {
        rect.width() / image.width
    } else {
        1.0
    };
    let cells: Vec<Rect> = image
        .cells
        .iter()
        .map(|cell| Rect::from_min_size(rect.min + cell.min.to_vec2() * scale, cell.size() * scale))
        .collect();
    text_overlay::overlay_galley(
        ui,
        rect.expand(1.0),
        rect.expand(1.0),
        text_overlay::SelectionVisual::Cells(&cells),
        pos,
        galley,
    );
}

/// Keep 1:1 texels aligned with physical pixels. Leave genuinely rescaled
/// images alone so they still respect the measured Markdown width and aspect.
pub(super) fn formula_paint_rect(rect: Rect, texture_size: egui::Vec2, ppp: f32) -> Rect {
    if ((rect.size() * ppp) - texture_size).abs().max_elem() <= 0.5 {
        Rect::from_min_size(rect.min.round_to_pixels(ppp), texture_size / ppp)
    } else {
        rect
    }
}

fn paint(ui: &Ui, rect: Rect, image: &MathImage) -> Rect {
    let rect = formula_paint_rect(rect, image.texture.size_vec2(), ui.pixels_per_point());
    ui.painter().image(
        image.texture.id(),
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    rect
}

/// Rasterizes one formula without touching the cache. Used by tests; the
/// production path prepares the MathML once and reuses it across colors.
#[cfg(test)]
pub(super) fn render_math(
    tex: &str,
    display: bool,
    font_size: f32,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let mathml = prepare(tex, display)?;
    layout_and_raster(&mathml, font_size, rgba, ppp)
}

#[cfg(test)]
fn layout_and_raster(
    mathml: &str,
    font_size: f32,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let font = math_font()?;
    let root = formulary::parse(mathml).map_err(|error| error.to_string())?;
    let laid = layout(&root, font, &LayoutOptions { font_size });
    rasterize(&laid, font, rgba, ppp)
}

pub(super) fn math_font() -> Result<&'static MathFont<'static>, String> {
    static FONT: OnceLock<Result<MathFont<'static>, String>> = OnceLock::new();
    FONT.get_or_init(|| MathFont::new(STIX, 0).map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|error| error.clone())
}

pub(super) fn prepare(tex: &str, display: bool) -> Result<String, String> {
    let mathml = latex_to_mathml(tex, display)?;
    // Validate once now so a broken formula is cached as an error instead of
    // surfacing the same message from every layout attempt.
    formulary::parse(&mathml).map_err(|error| error.to_string())?;
    Ok(mathml)
}

fn latex_to_mathml(tex: &str, display: bool) -> Result<String, String> {
    let storage = pulldown_latex::Storage::new();
    let parser = pulldown_latex::Parser::new(tex, &storage);
    let events: Vec<_> = parser.collect();
    if let Some(error) = events.iter().find_map(|event| event.as_ref().err()) {
        return Err(error.to_string());
    }
    let mut mathml = String::new();
    let config = pulldown_latex::RenderConfig {
        display_mode: if display {
            pulldown_latex::config::DisplayMode::Block
        } else {
            pulldown_latex::config::DisplayMode::Inline
        },
        ..pulldown_latex::RenderConfig::default()
    };
    pulldown_latex::push_mathml(&mut mathml, events.into_iter(), config)
        .map_err(|error| error.to_string())?;
    let mathml = repair_pulldown_mathml(&mathml);
    if mathml.contains("<merror") {
        return Err("invalid math".to_string());
    }
    Ok(mathml)
}

/// pulldown-latex can emit bare `<` (invalid XML) and `&nbsp;`; formulary's XML
/// parser only accepts well-formed markup and the five predefined entities.
fn repair_pulldown_mathml(input: &str) -> String {
    let input = input
        .replace("&amp;nbsp;", "&#160;")
        .replace("&nbsp;", "&#160;");
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'<' => {
                let next = bytes.get(index + 1).copied();
                let is_tag = matches!(next, Some(b'/' | b'!' | b'?' | b'a'..=b'z' | b'A'..=b'Z'));
                if is_tag && let Some(end) = bytes[index..].iter().position(|byte| *byte == b'>') {
                    out.push_str(&repair_tag_spacing(&input[index..index + end + 1]));
                    index += end + 1;
                    continue;
                }
                out.push_str("&lt;");
                index += 1;
            }
            b'&' => {
                if let Some(end) = bytes[index..].iter().position(|byte| *byte == b';') {
                    let entity = &input[index..=index + end];
                    if is_xml_entity(entity) {
                        out.push_str(entity);
                        index += end + 1;
                        continue;
                    }
                }
                out.push_str("&amp;");
                index += 1;
            }
            _ => {
                let ch = input[index..].chars().next().unwrap_or('\u{FFFD}');
                out.push(ch);
                index += ch.len_utf8();
            }
        }
    }
    out
}

/// `pulldown-latex` can emit adjacent attributes without whitespace, e.g.
/// `<mo stretchy="true"minsize="1.8em">` for `\Big\lfloor`. XML parsers
/// reject that, so insert a space when a closing quote is directly followed by
/// another attribute name.
fn repair_tag_spacing(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len() + 4);
    let mut in_quote = false;
    let mut closed_quote = false;
    for ch in tag.chars() {
        if closed_quote && (ch.is_ascii_alphabetic() || matches!(ch, '_' | ':')) {
            out.push(' ');
        }
        closed_quote = false;
        if ch == '"' {
            if in_quote {
                in_quote = false;
                closed_quote = true;
            } else {
                in_quote = true;
            }
        }
        out.push(ch);
    }
    out
}

fn is_xml_entity(entity: &str) -> bool {
    if matches!(entity, "&amp;" | "&lt;" | "&gt;" | "&quot;" | "&apos;") {
        return true;
    }
    let Some(body) = entity
        .strip_prefix("&#")
        .and_then(|body| body.strip_suffix(';'))
    else {
        return false;
    };
    let (hex, digits) = if let Some(rest) = body.strip_prefix(['x', 'X']) {
        (true, rest)
    } else {
        (false, body)
    };
    !digits.is_empty()
        && digits.chars().all(|ch| {
            if hex {
                ch.is_ascii_hexdigit()
            } else {
                ch.is_ascii_digit()
            }
        })
}

pub(super) fn rasterize(
    laid: &formulary::Layout,
    font: &MathFont<'_>,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let width_px = (PAD_PX * 2.0 + laid.width * ppp).ceil().max(1.0) as u32;
    let height_px = (PAD_PX * 2.0 + (laid.ascent + laid.descent) * ppp)
        .ceil()
        .max(1.0) as u32;
    if width_px > MAX_PIXMAP_PX || height_px > MAX_PIXMAP_PX {
        return Err("formula is too large to rasterize".to_string());
    }

    let factor = coverage_sample_factor(width_px, height_px);
    let transform = tiny_skia::Transform::from_scale(factor as f32, factor as f32);
    let mut pixmap = tiny_skia::Pixmap::new(width_px * factor, height_px * factor)
        .ok_or_else(|| "pixmap allocation failed".to_string())?;
    let mut paint = tiny_skia::Paint::default();
    // Every item uses the same ink. Rasterize only its coverage so averaging
    // transparent pixels cannot desaturate the ink or darken colored edges.
    paint.set_color(tiny_skia::Color::WHITE);
    paint.anti_alias = true;

    let face = FontRef::from_index(STIX, 0).map_err(|error| error.to_string())?;
    let outlines = face.outline_glyphs();
    let em = font.units_per_em().max(1.0);
    let mut cells = Vec::new();

    for item in &laid.items {
        match item {
            formulary::Item::Glyph {
                id,
                x,
                y,
                size,
                advance,
                mirrored,
                ..
            } => {
                let Some(glyph) = outlines.get(SkrifaGlyphId::new(u32::from(id.0))) else {
                    continue;
                };
                let scale = size / em;
                let (tx, sx) = if *mirrored {
                    (x + advance, -scale)
                } else {
                    (*x, scale)
                };
                // A selection cell follows the glyph's advance and script size;
                // this keeps superscripts and subscripts in their own smaller
                // boxes instead of washing the formula's full line height.
                let left = PAD_PX + x * ppp;
                let right = PAD_PX + (x + advance) * ppp;
                let baseline = PAD_PX + (laid.ascent + y) * ppp;
                let top = (baseline - size * 0.82 * ppp).max(PAD_PX);
                let bottom = (baseline + size * 0.2 * ppp).min(height_px as f32 - PAD_PX);
                if right - left >= 0.05 && bottom > top {
                    cells.push(Rect::from_min_max(
                        egui::pos2(left, top),
                        egui::pos2(right, bottom),
                    ));
                }
                let mut pen = GlyphPen {
                    path: tiny_skia::PathBuilder::new(),
                    tx,
                    sx,
                    scale,
                    glyph_y: *y,
                    ascent: laid.ascent,
                    ppp,
                };
                if glyph
                    .draw(
                        DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                        &mut pen,
                    )
                    .is_err()
                {
                    continue;
                }
                if let Some(path) = pen.path.finish() {
                    pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, None);
                }
            }
            formulary::Item::Rule { x, y, w, h, .. } => {
                let rx = PAD_PX + x * ppp;
                let ry = PAD_PX + (laid.ascent + y) * ppp;
                if let Some(rect) =
                    tiny_skia::Rect::from_xywh(rx, ry, (w * ppp).max(0.0), (h * ppp).max(0.0))
                {
                    pixmap.fill_rect(rect, &paint, transform, None);
                }
            }
            _ => {}
        }
    }

    Ok(MathRaster {
        width: width_px,
        height: height_px,
        #[cfg(test)]
        baseline_from_top: PAD_PX + laid.ascent * ppp,
        rgba: resolve_coverage(&pixmap, factor as usize, rgba),
        cells,
    })
}

pub(super) fn coverage_sample_factor(width: u32, height: u32) -> u32 {
    [4, 2]
        .into_iter()
        .find(|&factor| {
            width * factor <= MAX_PIXMAP_PX
                && height * factor <= MAX_PIXMAP_PX
                && (width * height) <= SUPERSAMPLE_PIXEL_BUDGET / (factor * factor)
        })
        .unwrap_or(1)
}

/// Box-filter the high-resolution mask exactly once, using only samples inside
/// each destination pixel. Averaging coverage (not colors) preserves subpixel
/// strokes without blurring the adjacent pixels or creating a sharpening halo.
fn resolve_coverage(pixmap: &tiny_skia::Pixmap, factor: usize, ink: [u8; 4]) -> Vec<u8> {
    let [r, g, b, opacity] = ink;
    let pitch = pixmap.width() as usize;
    let denom = (factor * factor * 255) as u32;
    let mut rgba = Vec::with_capacity(pixmap.pixels().len() / (factor * factor) * 4);
    for rows in pixmap.pixels().chunks_exact(pitch * factor) {
        for x in (0..pitch).step_by(factor) {
            let coverage: u32 = rows
                .chunks_exact(pitch)
                .flat_map(|row| &row[x..x + factor])
                .map(|sample| u32::from(sample.alpha()))
                .sum();
            let alpha = ((coverage * u32::from(opacity) + denom / 2) / denom) as u8;
            rgba.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    rgba
}

struct GlyphPen {
    path: tiny_skia::PathBuilder,
    tx: f32,
    sx: f32,
    scale: f32,
    glyph_y: f32,
    ascent: f32,
    ppp: f32,
}

impl GlyphPen {
    fn map(&self, fx: f32, fy: f32) -> (f32, f32) {
        let px = PAD_PX + (self.tx + fx * self.sx) * self.ppp;
        let py = PAD_PX + (self.ascent + self.glyph_y) * self.ppp - fy * self.scale * self.ppp;
        (px, py)
    }
}

impl OutlinePen for GlyphPen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.path.move_to(px, py);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.path.line_to(px, py);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (cx, cy) = self.map(cx, cy);
        let (px, py) = self.map(x, y);
        self.path.quad_to(cx, cy, px, py);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map(cx0, cy0);
        let (c1x, c1y) = self.map(cx1, cy1);
        let (px, py) = self.map(x, y);
        self.path.cubic_to(c0x, c0y, c1x, c1y, px, py);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

pub(super) fn quantize_ppp(ppp: f32) -> f32 {
    let ppp = if ppp.is_finite() { ppp } else { 1.0 };
    // Quarter-point buckets let a 1.2/1.3 style scale mismatch resample the
    // texture by several percent, which shows up as blurry glyph edges. A
    // 1/16 bucket keeps the cache bounded without visible scaling.
    let quantized = (ppp.max(0.25) * 16.0).round() / 16.0;
    if quantized.is_finite() && quantized > 0.0 {
        quantized
    } else {
        1.0
    }
}

pub(super) fn hash_key(key: &RasterKey) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}
