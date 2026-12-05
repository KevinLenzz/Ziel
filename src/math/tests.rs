use super::cache::math_sources;
use super::render::{
    coverage_sample_factor, formula_paint_rect, math_font, rasterize, render_math,
};
use super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn inline_formula_renders_pixels() {
    let raster =
        render_math("E = mc^2", false, 16.0, [0, 0, 0, 255], 1.0).expect("inline formula renders");
    assert!(raster.width > 0 && raster.height > 0);
    assert!(raster.rgba.iter().any(|alpha| *alpha > 0));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn thin_rule_keeps_fractional_coverage_on_both_sides_of_a_pixel_boundary() {
    let font = math_font().expect("embedded math font");
    for ink in [[12, 34, 56, 255], [210, 224, 239, 144]] {
        let laid = formulary::Layout {
            width: 12.,
            ascent: 1.,
            descent: 3.,
            items: vec![formulary::Item::Rule {
                x: 0.,
                y: -0.2,
                w: 12.,
                h: 0.4,
                color: None,
            }],
        };
        let raster = rasterize(&laid, font, ink, 1.).expect("thin rule");
        let stride = raster.width as usize * 4;
        let center: Vec<_> = raster
            .rgba
            .chunks_exact(stride)
            .map(|row| &row[20..24])
            .collect();
        for pixel in &center[1..=2] {
            assert_eq!(&pixel[..3], &ink[..3]);
            let expected = f32::from(ink[3]) * 0.2;
            assert!(
                (f32::from(pixel[3]) - expected).abs() <= 6.,
                "expected 20% coverage in both rows, got {center:?}"
            );
        }
        assert!(
            center
                .iter()
                .enumerate()
                .all(|(i, pixel)| (1..=2).contains(&i) || pixel[3] == 0),
            "AA must not bleed into other rows"
        );
    }
    assert_eq!(coverage_sample_factor(255, 75), 4);
    assert_eq!(coverage_sample_factor(2048, 95), 2);
    assert_eq!(coverage_sample_factor(MAX_PIXMAP_PX, 1024), 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gaussian_integral_uses_linear_sampling_and_aligns_only_at_native_size() {
    let ctx = Context::default();
    let cache = MathCache::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        cache.show(
            ui,
            Color32::BLACK,
            Color32::GRAY,
            Lang::Zh,
            r"\int_0^\infty e^{-x^2}\,\mathrm{d}x=\frac{\sqrt{\pi}}{2}",
            false,
        );
    });
    let formula = output
        .textures_delta
        .set
        .iter()
        .find(|(id, _)| **id != egui::TextureId::default())
        .and_then(|(_, images)| images.first())
        .expect("integral texture uploaded");
    assert_eq!(formula.options, TextureOptions::LINEAR);
    output.textures_delta.clear();

    let texture_size = egui::vec2(150., 54.);
    let ppp = 1.5;
    let rect = Rect::from_min_size(egui::pos2(10.2, 4.1), texture_size / ppp);
    let aligned = formula_paint_rect(rect, texture_size, ppp);
    assert_eq!(aligned.min * ppp, egui::pos2(15., 6.));
    assert_eq!(aligned.size(), rect.size());
    let narrow = Rect::from_min_size(rect.min, rect.size() * 0.6);
    assert_eq!(formula_paint_rect(narrow, texture_size, ppp), narrow);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn display_formula_is_taller_and_baseline_is_inside() {
    let inline =
        render_math("E = mc^2", false, 16.0, [0, 0, 0, 255], 1.0).expect("inline formula renders");
    let display = render_math(
        r"\sum_{i=0}^{n} i = \frac{n(n+1)}{2}",
        true,
        16.0,
        [0, 0, 0, 255],
        1.0,
    )
    .expect("display formula renders");
    assert!(display.height > inline.height);
    assert!(display.baseline_from_top > 0.0);
    assert!(display.baseline_from_top < display.height as f32);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn broken_formula_is_an_error() {
    assert!(render_math(r"\frac{", false, 16.0, [0, 0, 0, 255], 1.0).is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn less_than_and_control_space_survive_mathml_repair() {
    let cases = r"|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}";
    assert!(render_math(cases, true, 16.0, [0, 0, 0, 255], 1.0).is_ok());
    assert!(
        render_math(
            r"\forall x \in \mathbb{R},\ \hat{x}",
            false,
            16.0,
            [0, 0, 0, 255],
            1.0,
        )
        .is_ok()
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn big_delimiters_and_floor_render() {
    let cases = [
        r"\Big\lfloor\frac{t}{Q}[x]_Q\Big\rfloor=\frac{t[x]_Q-|tx|_Q}{Q},",
        r"\left\lfloor\frac{a}{b}\right\rfloor",
        r"\Bigl\lfloor x \Bigr\rfloor",
    ];
    for tex in cases {
        render_math(tex, true, 16.0, [0, 0, 0, 255], 1.0)
            .unwrap_or_else(|error| panic!("{tex}: {error}"));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn failed_formula_shows_a_localized_tooltip() {
    let ctx = Context::default();
    let cache = MathCache::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480., 200.));
    let show = |ctx: &Context| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                cache.show(
                    ui,
                    Color32::BLACK,
                    Color32::GRAY,
                    Lang::Zh,
                    r"\frac{",
                    false,
                )
            },
        );
        output.textures_delta.clear();
        output
    };
    let first = show(&ctx);
    let center = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text().contains(r"\frac{") => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("the broken formula should fall back to its source");

    let mut hover = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            time: Some(1.0),
            events: vec![egui::Event::PointerMoved(center)],
            ..Default::default()
        },
        |ui| {
            cache.show(
                ui,
                Color32::BLACK,
                Color32::GRAY,
                Lang::Zh,
                r"\frac{",
                false,
            )
        },
    );
    hover.textures_delta.clear();
    let mut shown = false;
    for time in [2.0, 2.5, 3.0] {
        let mut settled = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                cache.show(
                    ui,
                    Color32::BLACK,
                    Color32::GRAY,
                    Lang::Zh,
                    r"\frac{",
                    false,
                )
            },
        );
        for shape in &settled.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                shown |= text.galley.text().contains("无法渲染该公式");
            }
        }
        settled.textures_delta.clear();
        if shown {
            break;
        }
    }
    assert!(
        shown,
        "hovering the fallback should show the localized error"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_narrower_pane_reuses_the_formula_raster() {
    let ctx = Context::default();
    let cache = MathCache::default();
    let formula = [r"\frac{\sqrt{x^2+1}}{2}", r"\int_0^1 t^2\,\mathrm{d}t"]
        .repeat(6)
        .join(" + ");
    let render = |width: f32| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 200.),
                )),
                ..Default::default()
            },
            |ui| {
                cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, &formula, false);
            },
        );
        let upload = output
            .textures_delta
            .set
            .keys()
            .any(|id| *id != egui::TextureId::default());
        output.textures_delta.clear();
        let mesh = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .expect("display formula image");
        (mesh.texture_id, mesh.calc_bounds().width(), upload)
    };
    let (wide_id, wide, uploaded) = render(640.);
    let layouts = cache.layout_call_count();
    assert!(uploaded && layouts > 0);
    let (narrow_id, narrow, uploaded) = render(320.);
    assert!(narrow < wide);
    assert!(
        !uploaded,
        "changing the available width must not upload a new texture"
    );
    assert_eq!(narrow_id, wide_id);
    assert_eq!(cache.layout_call_count(), layouts);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dragging_from_text_across_a_formula_copies_the_latex() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
    let render = |events, time| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("before");
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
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
    let after = text_rect("after").expect("after label");
    let start = before.left_center() + egui::vec2(1.0, 0.0);
    let end = after.right_center() - egui::vec2(1.0, 0.0);
    let formula = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
            egui::Shape::Rect(rect) if rect.brush.is_some() => Some(rect.rect),
            _ => None,
        })
        .expect("formula image");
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
    let mid = render(vec![egui::Event::PointerMoved(formula.center())], 1.1);
    let selection = crate::app_visuals(false).selection.bg_fill;
    let highlights_of = |output: &egui::FullOutput| -> Vec<Rect> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == selection && rect.rect.intersects(formula) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect()
    };
    let bounds = |cells: &[Rect]| {
        cells.iter().fold(Rect::NOTHING, |mut union, cell| {
            union = union.union(*cell);
            union
        })
    };
    let partial = highlights_of(&mid);
    assert!(!partial.is_empty(), "formula selection highlight");
    let partial_bounds = bounds(&partial);
    assert!(
        partial_bounds.left() <= formula.left() + 2.0,
        "the drag starts at the formula's left edge: {partial_bounds:?} vs {formula:?}"
    );
    assert!(
        partial_bounds.right() < formula.right() - 1.0,
        "a partial drag must not wash the whole formula: {partial_bounds:?} vs {formula:?}"
    );
    assert!(
        partial
            .iter()
            .all(|cell| cell.width() < formula.width() * 0.8),
        "selection is painted per glyph, not as one block: {partial:?}"
    );
    render(vec![egui::Event::PointerMoved(end)], 1.2);
    let released = render(vec![release], 1.3);
    let full = highlights_of(&released);
    assert!(full.len() >= 3, "expected one mask per glyph: {full:?}");
    let full_bounds = bounds(&full);
    assert!(
        full_bounds.left() <= formula.left() + 2.0 && full_bounds.right() >= formula.right() - 4.0,
        "selecting past the formula covers every glyph cell: {full_bounds:?} vs {formula:?}"
    );
    assert!(
        full.iter().all(|cell| cell.width() < formula.width() * 0.8),
        "selection is painted per glyph, not as one block: {full:?}"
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
        copied.contains("$E=mc^2$"),
        "missing formula source: {copied:?}"
    );
    assert!(
        copied.contains("after"),
        "missing trailing text: {copied:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_suppressed_formula_overlay_paints_no_selection_cells() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::default();
    cache.set_selection_suppressed(true);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
    let render = |events, time| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("before");
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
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
    let after = text_rect("after").expect("after label");
    let formula = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
            _ => None,
        })
        .expect("formula image");
    let start = before.left_center() + egui::vec2(1.0, 0.0);
    let end = after.right_center() - egui::vec2(1.0, 0.0);
    let press = egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![egui::Event::PointerMoved(start), press], 1.0);
    let mid = render(vec![egui::Event::PointerMoved(end)], 1.1);
    let selection = crate::app_visuals(false).selection.bg_fill;
    let highlights = mid.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == selection && rect.rect.intersects(formula))
    });
    assert!(
        !highlights,
        "a separator drag must not paint selection cells over a formula"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dragging_across_lines_includes_an_inline_formula() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 240.));
    let render = |events, time| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("before line");
                        cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                        ui.label("tail");
                    });
                    ui.label("after line");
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
    let before = text_rect("before line").expect("before line label");
    let after = text_rect("after line").expect("after line label");
    let formula = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
            _ => None,
        })
        .expect("formula image");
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
    // Quick cross-line drags can jump from the line above straight to the
    // line below without a pointer sample inside the formula rectangle.
    let mid = render(vec![egui::Event::PointerMoved(end)], 1.1);
    let selection = crate::app_visuals(false).selection.bg_fill;
    let highlights: Vec<Rect> = mid
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.fill == selection && rect.rect.intersects(formula) => {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    assert!(
        !highlights.is_empty(),
        "an inline formula inside a cross-line drag must be highlighted"
    );
    render(vec![egui::Event::PointerMoved(end)], 1.2);
    render(vec![release], 1.3);
    let copied = render(vec![egui::Event::Copy], 1.4)
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .expect("copy command");
    assert!(copied.contains("before line"), "got {copied:?}");
    assert!(copied.contains("$E=mc^2$"), "got {copied:?}");
    assert!(copied.contains("after line"), "got {copied:?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn clicking_a_formula_does_not_wash_the_image() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
    let render = |events, time| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("before");
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                    ui.label("after");
                });
            },
        );
        output.textures_delta.clear();
        output
    };
    let first = render(vec![], 0.0);
    let formula = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
            egui::Shape::Rect(rect) if rect.brush.is_some() => Some(rect.rect),
            _ => None,
        })
        .expect("formula image");
    let center = formula.center();
    let button = |pressed| egui::Event::PointerButton {
        pos: center,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![egui::Event::PointerMoved(center), button(true)], 1.0);
    let after = render(vec![button(false)], 1.1);
    let selection = crate::app_visuals(false).selection.bg_fill;
    let washed = after.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == selection && rect.rect.intersects(formula))
    });
    assert!(
        !washed,
        "a plain click must not paint a selection background over the formula"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cache_hits_and_recolors_reuse_the_layout() {
    let cache = MathCache::default();
    let key = RasterKey::new("x^2", false, 16.0, Color32::BLACK, 1.0);
    cache.formula(&key).expect("first layout");
    assert_eq!(cache.layout_call_count(), 1);
    cache.formula(&key).expect("cached layout");
    assert_eq!(cache.layout_call_count(), 1);
    let other = RasterKey::new("x^2", false, 16.0, Color32::RED, 1.0);
    cache.formula(&other).expect("recolored raster");
    assert_eq!(cache.layout_call_count(), 1);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn math_sources_match_the_viewer_and_skip_code() {
    let text = "inline $x$ and $20 and $30\n\n```\n$no$\n```\n\n$$y$$";
    let sources = math_sources(text);
    assert!(
        sources.iter().any(|(tex, display)| tex == "x" && !display),
        "inline math: {sources:?}"
    );
    assert!(
        sources.iter().any(|(tex, display)| tex == "y" && *display),
        "display math: {sources:?}"
    );
    assert!(
        sources.iter().all(|(tex, _)| tex != "no"),
        "code fences are not formulas: {sources:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn warm_jobs_follow_visible_then_selected_then_background() {
    let mut warm = BinaryHeap::new();
    for (seq, (tex, priority)) in [
        ("background", MathPriority::Background),
        ("visible", MathPriority::Visible),
        ("selected", MathPriority::Selected),
    ]
    .into_iter()
    .enumerate()
    {
        warm.push(WarmJob {
            priority,
            seq: seq as u64,
            key: RasterKey::new(tex, false, 16.0, Color32::BLACK, 1.0),
        });
    }
    assert_eq!(warm.pop().unwrap().priority, MathPriority::Visible);
    assert_eq!(warm.pop().unwrap().priority, MathPriority::Selected);
    assert_eq!(warm.pop().unwrap().priority, MathPriority::Background);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn background_render_uploads_a_texture_when_pumped() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::asynchronous();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 120.));
    let run = || {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "x^2", true);
            },
        );
        output.textures_delta.clear();
        output
    };
    let first = run();
    assert!(
        cache.has_pending(),
        "an unseen formula must enter the background queue"
    );
    assert!(
        !first
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
        "the first frame shows a sized placeholder, not unrendered text"
    );
    for _ in 0..400 {
        cache.pump(&ctx);
        if !cache.has_pending() {
            break;
        }
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!cache.has_pending(), "the background raster should finish");
    let second = run();
    assert!(
        second
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
        "the next frame paints the uploaded formula texture"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn background_workers_wake_again_after_idling() {
    let ctx = Context::default();
    ctx.set_visuals(crate::app_visuals(false));
    let cache = MathCache::asynchronous();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 120.));
    let show = |tex: &str| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, tex, true);
            },
        );
        output.textures_delta.clear();
        output
    };
    let pump = || {
        for _ in 0..400 {
            cache.pump(&ctx);
            if !cache.has_pending() {
                break;
            }
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!cache.has_pending(), "the background queue did not drain");
    };
    let _ = show("x^2");
    pump();
    // Give native workers enough time to park on the condition variable.
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::sleep(std::time::Duration::from_millis(30));
    let _ = show("y^2");
    pump();
    let ready = show("y^2");
    assert!(
        ready
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
        "a second formula after an idle worker must wake and render"
    );
}
