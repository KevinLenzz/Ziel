use std::io;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui::{
    FontDefinitions,
    epaint::text::{Fonts, TextOptions},
};

use eframe::egui::{Color32, ColorImage, FontId, Galley, epaint::text::FontsView, vec2};
use image::{Rgb, RgbImage};

use crate::{Palette, image_output};

const WIDTH: u32 = 1200;
const MAX_HEIGHT: u32 = 24_000;
const MARGIN: u32 = 48;
const PAD: u32 = 28;
const LABEL_GAP: u32 = 12;
const SECTION_GAP: u32 = 24;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save(
    definitions: FontDefinitions,
    colors: Palette,
    question: String,
    answer: String,
) -> io::Result<image_output::Artifact> {
    image_output::save_pair(&render(definitions, colors, question, answer)?)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn export(
    ctx: &eframe::egui::Context,
    colors: Palette,
    question: String,
    answer: String,
) -> io::Result<image_output::Artifact> {
    // WebRunner registers the browser's font fallback on this context.
    let scale = ctx.pixels_per_point();
    let image = ctx.fonts_mut(|fonts| render_with_fonts(fonts, scale, colors, question, answer))?;
    image_output::save_pair(&image)
}

#[cfg(not(target_arch = "wasm32"))]
fn render(
    definitions: FontDefinitions,
    colors: Palette,
    question: String,
    answer: String,
) -> io::Result<RgbImage> {
    let mut fonts = Fonts::new(
        TextOptions {
            max_texture_side: 4096,
            ..Default::default()
        },
        definitions,
    );
    // One layout point per output pixel lets us copy the same glyph bitmaps egui uses.
    render_with_fonts(
        &mut fonts.with_pixels_per_point(1.),
        1.,
        colors,
        question,
        answer,
    )
}

fn render_with_fonts(
    fonts: &mut FontsView<'_>,
    scale: f32,
    colors: Palette,
    question: String,
    answer: String,
) -> io::Result<RgbImage> {
    let width = (WIDTH - 2 * (MARGIN + PAD)) as f32 / scale;
    let mut sections = Vec::with_capacity(2);
    let mut top = MARGIN;
    for (label, text) in [("问题", question), ("回答", answer)] {
        let label =
            fonts.layout_no_wrap(label.into(), FontId::proportional(24. / scale), colors.ink);
        let body = fonts.layout(text, FontId::proportional(32. / scale), colors.ink, width);
        let label_y = top + PAD;
        let body_y = label_y + pixel_height(&label) + LABEL_GAP;
        let bottom = body_y
            .saturating_add(pixel_height(&body))
            .saturating_add(PAD);
        if bottom > MAX_HEIGHT - MARGIN || body.elided {
            return Err(io::Error::other("问答过长，无法生成单张 PNG"));
        }
        sections.push((top, bottom, label_y, label, body_y, body));
        top = bottom + SECTION_GAP;
    }

    if fonts.font_atlas_fill_ratio() >= 1. {
        return Err(io::Error::other("问答包含过多不同字形，无法生成完整图片"));
    }
    let height = top - SECTION_GAP + MARGIN;
    let atlas = fonts.image();
    let mut image = RgbImage::from_pixel(WIDTH, height, rgb(colors.paper));
    for (index, (top, bottom, label_y, label, body_y, body)) in sections.into_iter().enumerate() {
        if index == 0 {
            for y in top..bottom {
                for x in MARGIN..WIDTH - MARGIN {
                    image.put_pixel(x, y, rgb(colors.sidebar));
                }
            }
        } else {
            for x in MARGIN..WIDTH - MARGIN {
                image.put_pixel(x, top, rgb(colors.divider));
            }
        }
        paint_text(&mut image, &atlas, &label, label_y, colors.ink);
        paint_text(&mut image, &atlas, &body, body_y, colors.ink);
    }
    Ok(image)
}

fn pixel_height(galley: &Galley) -> u32 {
    (galley.size().y.max(galley.mesh_bounds.bottom()) * galley.pixels_per_point).ceil() as u32
}

fn rgb(color: Color32) -> Rgb<u8> {
    Rgb([color.r(), color.g(), color.b()])
}

fn paint_text(image: &mut RgbImage, atlas: &ColorImage, galley: &Galley, y: u32, ink: Color32) {
    let origin = vec2((MARGIN + PAD) as f32, y as f32);
    let ink = rgb(ink).0;
    for row in &galley.rows {
        for glyph in &row.glyphs {
            let uv = glyph.uv_rect;
            let scale = galley.pixels_per_point;
            let pos = origin
                + row.pos.to_vec2() * scale
                + ((glyph.pos + uv.offset).to_vec2() * scale).round();
            let (x0, y0) = (pos.x.round() as i32, pos.y.round() as i32);
            let [sx, sy] = uv.min.map(usize::from);
            let [ex, ey] = uv.max.map(usize::from);
            for (dy, ay) in (sy..ey).enumerate() {
                for (dx, ax) in (sx..ex).enumerate() {
                    let pixel = atlas[(ax, ay)];
                    let alpha = u16::from(pixel.a());
                    let x = x0 + dx as i32;
                    let y = y0 + dy as i32;
                    if alpha == 0 || x < 0 || y < 0 {
                        continue;
                    }
                    if let Some(dest) = image.get_pixel_mut_checked(x as u32, y as u32) {
                        let color = if glyph.is_color {
                            let [r, g, b, _] = pixel.to_srgba_unmultiplied();
                            [r, g, b]
                        } else {
                            ink
                        };
                        for (background, foreground) in dest.0.iter_mut().zip(color) {
                            *background = ((u16::from(*background) * (255 - alpha)
                                + u16::from(foreground) * alpha
                                + 127)
                                / 255) as u8;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn long_pair_wraps_and_encodes_the_end_of_the_answer() {
        let colors = Palette::new(false);
        let short = render(
            crate::font_definitions(),
            colors,
            "Question".into(),
            "Answer".into(),
        )
        .unwrap();
        let path = save(
            crate::font_definitions(),
            colors,
            "完整问题。 ".repeat(450),
            format!("{}\nEnd of answer", "完整回答。 ".repeat(100)),
        )
        .unwrap();
        let decoded = image::open(&path);
        std::fs::remove_file(&path).unwrap();
        let decoded = decoded.unwrap().into_rgb8();
        assert_eq!(decoded.width(), WIDTH);
        assert!(decoded.height() > short.height() + 1000);
        let tail = decoded.height() - MARGIN - PAD - 38;
        assert!(
            (tail..decoded.height() - MARGIN - PAD)
                .any(|y| (MARGIN + PAD..MARGIN + PAD + 180)
                    .any(|x| decoded.get_pixel(x, y).0[0] < 128)),
            "the final line must be painted above the bottom padding"
        );
    }

    #[test]
    fn oversized_pair_is_rejected_instead_of_cropped() {
        let result = render(
            FontDefinitions::default(),
            Palette::new(false),
            "Question".into(),
            "Answer\n".repeat(2_000),
        );
        assert_eq!(
            result.unwrap_err().to_string(),
            "问答过长，无法生成单张 PNG"
        );
    }
}
