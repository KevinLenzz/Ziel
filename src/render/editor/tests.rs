use super::doc::completion_candidates;
use super::view::logical_line_starts;

use super::*;

#[test]
fn completion_prefers_keywords_and_document_identifiers() {
    let candidates = completion_candidates(Some("rust"), "fn main() { let value = 1; }", "va");
    assert!(candidates.iter().any(|word| word == "value"));
    let candidates = completion_candidates(Some("rust"), "", "ma");
    assert!(candidates.iter().any(|word| word == "match"));
}

#[test]
fn prefix_replacement_keeps_the_rest_of_the_text() {
    let mut doc = EditorDoc::new(Path::new("sample.rs"), "let va = 1;".into());
    doc.completion.range = 4..6;
    let index = doc.replace_prefix(&doc.completion.clone(), "value");
    assert_eq!(doc.text, "let value = 1;");
    assert_eq!(index, "let value".chars().count());
}

#[test]
fn cursor_move_without_typing_dismisses_completion() {
    let mut doc = EditorDoc::new(Path::new("sample.rs"), "let value = 1;".into());
    doc.refresh_completion(7, true, Some("rust"));
    assert!(doc.completion.open, "typing a prefix opens the popup");
    doc.dismiss_completion_on_cursor_move(3);
    assert!(!doc.completion.open, "clicking elsewhere closes it");
}

fn render_code_galley(wrap: SoftWrap) -> std::sync::Arc<egui::Galley> {
    let ctx = egui::Context::default();
    let textures = std::collections::HashMap::new();
    let art = crate::Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: crate::theme::Palette::new(false),
        textures: &textures,
    };
    let highlighter = CodeHighlighter::new();
    let mut doc = EditorDoc::new(
        Path::new("long.txt"),
        format!("{}\nsecond line", "x".repeat(300)),
    );
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 240.));
    let mut last = None;
    for _ in 0..2 {
        // The first frame measures the scroll area.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    &art,
                    Lang::Zh,
                    Path::new("long.txt"),
                    &mut doc,
                    EditorPaint {
                        highlighter: &highlighter,
                        theme: CodeTheme::default(),
                        font_size: 14.,
                        wrap,
                    },
                );
            },
        );
        output.textures_delta.clear();
        last = Some(output);
    }
    last.expect("frame output")
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                Some(text.galley.clone())
            }
            _ => None,
        })
        .expect("code galley")
}

/// Renders the same document at one pane width and returns the code
/// galley. `show` is called repeatedly because the scroll area measures its
/// viewport on the first frame.
fn render_at_width(ctx: &egui::Context, doc: &mut EditorDoc, width: f32) -> egui::FullOutput {
    let textures = std::collections::HashMap::new();
    let art = crate::Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: crate::theme::Palette::new(false),
        textures: &textures,
    };
    let highlighter = CodeHighlighter::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 240.));
    let mut last = None;
    for _ in 0..3 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    &art,
                    Lang::Zh,
                    Path::new("long.txt"),
                    doc,
                    EditorPaint {
                        highlighter: &highlighter,
                        theme: CodeTheme::default(),
                        font_size: 14.,
                        wrap: SoftWrap::Wrap,
                    },
                );
            },
        );
        output.textures_delta.clear();
        last = Some(output);
    }
    last.expect("frame output")
}

fn code_galley(output: &egui::FullOutput) -> std::sync::Arc<egui::Galley> {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                Some(text.galley.clone())
            }
            _ => None,
        })
        .expect("code galley")
}

#[test]
fn soft_wrap_follows_pane_width_changes() {
    let ctx = egui::Context::default();
    let mut doc = EditorDoc::new(
        Path::new("long.txt"),
        format!("{}\nsecond line", "x".repeat(300)),
    );
    let wide = code_galley(&render_at_width(&ctx, &mut doc, 640.));
    let narrow = code_galley(&render_at_width(&ctx, &mut doc, 260.));
    let tiny = code_galley(&render_at_width(&ctx, &mut doc, 180.));
    assert!(
        narrow.size().x + 20. < wide.size().x,
        "the editor must rewrap when the pane narrows: wide={:?} narrow={:?}",
        wide.size(),
        narrow.size()
    );
    assert!(
        narrow.rows.len() > wide.rows.len(),
        "a narrower pane needs more visual rows: wide={} narrow={}",
        wide.rows.len(),
        narrow.rows.len()
    );
    assert!(
        tiny.size().x < 180.,
        "the editor must not demand more than the MIN_PANE width: {:?}",
        tiny.size()
    );
    assert!(
        tiny.rows.len() > narrow.rows.len(),
        "the minimum pane width still wraps: narrow={} tiny={}",
        narrow.rows.len(),
        tiny.rows.len()
    );
    // The galley must fill the pane, not sit in a narrow column with a
    // blank strip on the right. 180 minus gutter and frame padding.
    assert!(
        tiny.size().x > 100.,
        "wrapped text must use the pane width, not a clipped column: {:?}",
        tiny.size()
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn line_numbers_stay_outside_the_edit_frame_as_the_pane_narrows() {
    let ctx = egui::Context::default();
    let mut doc = EditorDoc::new(
        Path::new("long.txt"),
        format!("{}\nsecond line", "x".repeat(32)),
    );
    for width in [640., crate::panes::MIN_PANE] {
        let output = render_at_width(&ctx, &mut doc, width);
        let find_text = |matches: fn(&str) -> bool| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if matches(text.galley.text()) => Some(text),
                _ => None,
            })
        };
        let code = find_text(|text| text.starts_with("xxx")).expect("code galley");
        let frame = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.rect.contains(code.pos) => Some(rect.rect),
                _ => None,
            })
            .min_by(|a, b| a.width().total_cmp(&b.width()))
            .expect("TextEdit frame");
        let starts = logical_line_starts(&code.galley);
        assert_eq!(starts.len(), 2);
        for (index, number) in [find_text(|text| text == "1"), find_text(|text| text == "2")]
            .into_iter()
            .enumerate()
        {
            let number = number.expect("logical line number");
            assert!(
                number.visual_bounding_rect().right() < frame.left(),
                "line number must stay left of the editor frame at width {width}: number={:?}, frame={frame:?}, code={:?}",
                number.visual_bounding_rect(),
                code.pos
            );
            assert!((number.pos.y - (code.pos.y + starts[index].1)).abs() <= 1.);
        }
        assert!(
            (width - frame.right()).abs() <= 1.,
            "frame must fill the remaining width: {frame:?}"
        );
    }
}

#[test]
fn prefer_line_scrolls_horizontally_in_a_narrow_pane() {
    let ctx = egui::Context::default();
    let textures = std::collections::HashMap::new();
    let art = crate::Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: crate::theme::Palette::new(false),
        textures: &textures,
    };
    let highlighter = CodeHighlighter::new();
    let mut doc = EditorDoc::new(Path::new("long.txt"), "x".repeat(400));
    let path = Path::new("long.txt");
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 240.));
    let frame = |events: Vec<egui::Event>, doc: &mut EditorDoc| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                predicted_dt: 1. / 60.,
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    &art,
                    Lang::Zh,
                    path,
                    doc,
                    EditorPaint {
                        highlighter: &highlighter,
                        theme: CodeTheme::default(),
                        font_size: 14.,
                        wrap: SoftWrap::PreferLine,
                    },
                );
            },
        )
    };
    let code_x = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("xxx") => {
                    Some(text.pos.x)
                }
                _ => None,
            })
            .expect("code galley")
    };
    let mut baseline = 0.;
    for _ in 0..3 {
        let mut output = frame(Vec::new(), &mut doc);
        baseline = code_x(&output);
        output.textures_delta.clear();
    }
    // Scroll right: without real horizontal overflow the galley stays put
    // and long lines remain hard-clipped at the pane edge.
    let mut max_shift: f32 = 0.;
    for _ in 0..12 {
        let events = vec![
            egui::Event::PointerMoved(screen.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(-400., 0.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let mut output = frame(events, &mut doc);
        max_shift = max_shift.max(baseline - code_x(&output));
        output.textures_delta.clear();
    }
    assert!(
        max_shift > 1.,
        "prefer-line must scroll horizontally in a narrow pane, shift={max_shift}"
    );
}

/// A pane dragged below the old 40-point title floor must not grow a blank
/// band above the file name. The title stays on the first control row.
#[test]
fn narrow_pane_keeps_the_title_on_the_first_row() {
    let ctx = egui::Context::default();
    let mut doc = EditorDoc::new(
        Path::new("Tavily_Search.rhai"),
        "fn request(ctx) {\n}".into(),
    );
    let output = render_at_width(&ctx, &mut doc, 140.);
    let title = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.pos.y),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min);
    assert!(title.is_finite(), "title text");
    assert!(
        title < 48.,
        "narrowing the pane must not insert blank space above the title, y={title}"
    );
}

#[test]
fn editor_toolbar_keeps_save_inside_a_minimum_width_pane() {
    let ctx = egui::Context::default();
    let mut doc = EditorDoc::new(Path::new("long.txt"), "fn main() {}\n".into());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(180., 240.));
    let output = render_at_width(&ctx, &mut doc, 180.);
    let save = i18n::t(Lang::Zh, I18nKey::EditorSave);
    let rect = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == save => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("save button label");
    assert!(
        screen.contains_rect(rect),
        "save button must stay inside a 180-point pane: {rect:?}"
    );
}

#[test]
fn wrap_modes_keep_the_gutter_on_logical_lines() {
    let prefer = render_code_galley(SoftWrap::PreferLine);
    assert_eq!(
        prefer.rows.len(),
        2,
        "prefer line must scroll horizontally instead of wrapping"
    );

    let wrapped = render_code_galley(SoftWrap::Wrap);
    assert!(
        wrapped.rows.len() > 2,
        "soft wrap must fold the long line into several visual rows"
    );
    let numbers: Vec<usize> = logical_line_starts(&wrapped)
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    assert_eq!(
        numbers,
        vec![1, 2],
        "wrapped continuations must not receive line numbers"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn read_and_save_round_trip() {
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ziel-editor-roundtrip-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("main.rs");
    std::fs::write(&file, "fn main() {}\n").unwrap();
    let mut doc = read(&root, &file, Lang::Zh).expect("read text file");
    assert_eq!(doc.text, "fn main() {}\n");
    assert_eq!(doc.language_label, "rs");
    assert!(!doc.is_dirty());
    doc.text.push_str("// edited\n");
    assert!(doc.is_dirty());
    save(&file, &doc.text).expect("save text file");
    doc.mark_saved();
    assert!(!doc.is_dirty());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "fn main() {}\n// edited\n"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn binary_files_are_rejected_on_native() {
    let root = std::env::temp_dir();
    let binary = root.join("ziel-editor-binary.bin");
    std::fs::write(&binary, [0u8, 159, 146, 150]).unwrap();
    assert!(read(&root, &binary, Lang::Zh).is_err());
    let _ = std::fs::remove_file(&binary);
}
