use super::*;

use crate::{Art, Palette, i18n::Lang, load_art, markdown::MarkdownCaches, mermaid::MermaidCache};
use egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Shape,
    TouchPhase, Vec2,
};
use egui_commonmark::CommonMarkCache;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn latest_shortcuts_jump_to_each_start_and_hide_at_the_bottom() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    conversation
        .pairs
        .push(Pair::new("Earlier question", "Earlier answer\n".repeat(20)));
    let latest_question = "Newest question\n".repeat(8);
    let latest_answer = format!("{}Last line", "Newest answer\n\n".repeat(26));
    conversation
        .pairs
        .push(Pair::new(latest_question.clone(), latest_answer.clone()));
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |conversation: &mut Conversation, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
            },
        );
        output.textures_delta.clear();
        output
    };
    let icon = |output: &egui::FullOutput, name| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                Some(mesh.calc_bounds().center())
            }
            _ => None,
        })
    };
    let mut output = render(&mut conversation, vec![]);
    let question = icon(&output, "jump-question").unwrap();
    let answer = icon(&output, "jump-answer").unwrap();
    let bottom = icon(&output, "jump-bottom").unwrap();
    let follow = icon(&output, "jump-follow").unwrap();
    assert!(question.x < answer.x && answer.x < bottom.x && bottom.x < follow.x);
    assert_eq!((question.x + follow.x) / 2., viewport.center().x);
    assert!(
        [question, bottom, follow]
            .iter()
            .all(|pos| pos.y == answer.y)
    );
    assert!(answer.y > viewport.bottom() - 40.);
    for (pos, jump) in [
        (question, Jump::LatestQuestion),
        (answer, Jump::LatestAnswer),
        (bottom, Jump::Bottom),
    ] {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(
            &mut conversation,
            vec![Event::PointerMoved(pos), button(true)],
        );
        render(&mut conversation, vec![button(false)]);
        assert_eq!(conversation.jump, Some(jump));
        assert!(!conversation.follow);
        render(&mut conversation, vec![]);
        output = render(&mut conversation, vec![]);
        // Answers render as Markdown, so a paragraph may be one galley with
        // soft-wrapped rows rather than the original byte-for-byte string.
        let needle = match jump {
            Jump::LatestAnswer => "Newest answer",
            Jump::Bottom | Jump::FollowLatest => "Last line",
            Jump::LatestQuestion | Jump::Pair(_) => "Newest question",
        };
        let (text, clip) = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(glyphs) if glyphs.galley.text().contains(needle) => {
                    Some((glyphs.visual_bounding_rect(), shape.clip_rect))
                }
                _ => None,
            })
            .expect("latest message is drawn");
        if jump == Jump::Bottom {
            // The action row and the reply metadata row sit below the answer
            // body, so the final text line ends a few dozen pixels above the
            // viewport bottom even when scrolled all the way down.
            assert!(
                (0. ..90.).contains(&(clip.bottom() - text.bottom())),
                "last line sits {} px above the bottom",
                clip.bottom() - text.bottom()
            );
            for name in ["jump-question", "jump-answer", "jump-bottom", "jump-follow"] {
                assert!(icon(&output, name).is_none());
            }
        } else {
            assert!(
                (0. ..20.).contains(&(text.top() - clip.top())),
                "message start {text:?} did not align with {clip:?}"
            );
        }
    }
    render(
        &mut conversation,
        vec![
            Event::PointerMoved(egui::pos2(150., 130.)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0., 180.),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    output = render(&mut conversation, vec![]);
    assert!(icon(&output, "jump-bottom").is_some());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn visible_neighbor_jumps_to_its_pair_and_wheel_moves_the_active_marker() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    for i in 1..=10 {
        conversation.pairs.push(Pair::new(
            format!("Question {i}"),
            "Answer\n".repeat(if i == 10 { 1 } else { i % 3 + 1 }),
        ));
    }
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |conversation: &mut Conversation, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
            },
        );
        output.textures_delta.clear();
        output
    };
    let output = render(&mut conversation, vec![]);
    assert_eq!(conversation.active, Some(0));
    let bars: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(bar)
                if bar.rect.height() == 3.
                    && (bar.rect.width() == 23. || bar.rect.width() == 12.) =>
            {
                assert!(
                    shape.clip_rect.contains_rect(bar.rect),
                    "marker clipped: {:?} in {:?}",
                    bar.rect,
                    shape.clip_rect
                );
                Some(bar.rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 6);
    assert_eq!(bars[0].center().y, viewport.center().y);
    let last = bars[5].center();
    assert!(last.x > viewport.right() - 34.);

    let button = |pressed| Event::PointerButton {
        pos: last,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    render(
        &mut conversation,
        vec![Event::PointerMoved(last), button(true)],
    );
    render(&mut conversation, vec![button(false)]);
    assert_eq!(conversation.jump, Some(Jump::Pair(5)));
    render(&mut conversation, vec![]);
    let after_jump = render(&mut conversation, vec![]);
    assert_eq!(conversation.active, Some(5));
    assert!(after_jump.shapes.iter().any(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == "Question 6" =>
            shape.clip_rect.contains_rect(text.visual_bounding_rect()),
        _ => false,
    }));

    render(
        &mut conversation,
        vec![
            Event::PointerMoved(egui::pos2(150., 130.)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0., 245.),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    for _ in 0..20 {
        render(&mut conversation, vec![]);
    }
    assert!(
        conversation.active.is_some_and(|index| index < 5),
        "wheel did not move the marker: {:?}",
        conversation.active
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn formulas_are_laid_out_once_and_cached_across_frames() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    conversation.pairs.push(Pair::new(
        "formula question",
        r"Inline $E=mc^2$.

$$\frac{1}{2}$$",
    ));
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |conversation: &mut Conversation| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
            },
        );
        output.textures_delta.clear();
        output
    };
    let _ = render(&mut conversation);
    let first = math.layout_call_count();
    assert!(first >= 1, "formulas should be laid out on the first frame");
    let _ = render(&mut conversation);
    assert_eq!(
        math.layout_call_count(),
        first,
        "the second frame must reuse the raster cache"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn streaming_pending_renders_finished_markdown_and_hides_open_blocks() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |progress: &str| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                let pending = PendingView {
                    regenerates: None,
                    question: "Draw a graph",
                    attachments: &[],
                    progress,
                    notices: &[],
                    reasoning: None,
                };
                conversation.show(ui, &art, true, Some(pending), &mut caches, Lang::Zh);
            },
        );
        output.textures_delta.clear();
        output
    };
    let texts = |output: &egui::FullOutput| -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    };

    let output = render("First paragraph\n\n```mermaid\ngraph TD\nA-->B\n");
    let visible = texts(&output);
    assert!(
        visible.iter().any(|text| text.contains("First paragraph")),
        "finished Markdown should render while streaming: {visible:?}"
    );
    assert!(
        !visible.iter().any(|text| text.contains("graph TD")),
        "an unfinished diagram must not leak its source: {visible:?}"
    );
    assert!(
        visible.iter().any(|text| text.contains("Mermaid")),
        "the placeholder should explain the open block: {visible:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn code_blocks_follow_the_separate_code_theme() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    conversation.pairs.push(Pair::new(
        "code question",
        "```rust\nfn main() {\n    let answer = 42;\n}\n```\n",
    ));
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let highlighter = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let code_theme = crate::theme::CodeTheme::preset(crate::theme::CodeThemeKind::Ink);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let mut favicons = crate::reply_meta::FaviconCache::default();
            let mut caches = MarkdownCaches {
                markdown: &mut cache,
                mermaid: &mut mermaid,
                math: &math,
                code: &highlighter,
                code_theme,
                favicons: &mut favicons,
            };
            conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
        },
    );
    output.textures_delta.clear();
    let background = output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == code_theme.background && rect.rect.width() > 100.)
    });
    assert!(
        background,
        "the dark code theme must paint its own background on a light app theme"
    );
    let galley = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(glyphs) if glyphs.galley.text().contains("fn main") => {
                Some(glyphs.galley.clone())
            }
            _ => None,
        })
        .expect("code text is laid out");
    assert!(
        galley
            .job
            .sections
            .iter()
            .any(|section| section.format.color == code_theme.keyword),
        "the code theme must color keywords"
    );
    assert!(!galley.text().contains("```"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn streaming_pending_renders_a_closed_diagram_as_a_block() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let mut favicons = crate::reply_meta::FaviconCache::default();
            let mut caches = MarkdownCaches {
                markdown: &mut cache,
                mermaid: &mut mermaid,
                math: &math,
                code: &code,
                code_theme: Default::default(),
                favicons: &mut favicons,
            };
            let pending = PendingView {
                regenerates: None,
                question: "Draw a graph",
                attachments: &[],
                progress: "Intro\n\n```mermaid\ngraph TD\nA-->B\n```\n",
                notices: &[],
                reasoning: None,
            };
            conversation.show(ui, &art, true, Some(pending), &mut caches, Lang::Zh);
        },
    );
    output.textures_delta.clear();
    let visible: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(visible.iter().any(|text| text.contains("Intro")));
    assert!(
        !visible.iter().any(|text| text.contains("graph TD")),
        "the closed diagram renders instead of its source: {visible:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn editing_question_wraps_long_prompts_like_the_answer() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(360., 520.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    let mut pair = Pair::new("LONG_QUESTION_START ".repeat(40), "Answer body");
    pair.editing = true;
    conversation.pairs.push(pair);
    let mut markdown = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut favicons = crate::reply_meta::FaviconCache::default();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            let mut caches = MarkdownCaches {
                markdown: &mut markdown,
                mermaid: &mut mermaid,
                math: &math,
                code: &code,
                code_theme: Default::default(),
                favicons: &mut favicons,
            };
            conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
        },
    );
    let mut output = output;
    output.textures_delta.clear();
    let rows = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text().contains("LONG_QUESTION_START") => {
                Some(text.galley.rows.len())
            }
            _ => None,
        })
        .expect("the question editor paints its text");
    assert!(
        rows > 1,
        "a long prompt must soft-wrap in the question editor, got {rows} row(s)"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn answer_metadata_shows_time_and_ctrl_click_opens_source() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 420.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    let mut pair = Pair::new("Question", "Answer");
    pair.created_at = Some(1_700_000_000);
    pair.sources = vec![SourceRef {
        url: "not-a-url".into(),
        title: "Source title".into(),
    }];
    conversation.pairs.push(pair);
    let mut markdown = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut favicons = crate::reply_meta::FaviconCache::default();
    let mut action = None;
    let mut render = |events, action: &mut Option<(usize, PairAction)>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut caches = MarkdownCaches {
                    markdown: &mut markdown,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                let frame_action = conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
                if frame_action.is_some() {
                    *action = frame_action;
                }
            },
        );
        output.textures_delta.clear();
        output
    };
    let first = render(vec![], &mut action);
    let clock = crate::reply_meta::format_time(1_700_000_000);
    assert!(
        first.shapes.iter().any(|shape| matches!(&shape.shape,
                Shape::Text(text) if text.galley.text() == clock)),
        "answer timestamp must be painted"
    );
    let icon = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == textures["globe"].id() => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .expect("source fallback icon");
    let pos = icon.center();
    let ctrl = Modifiers {
        ctrl: true,
        ..Default::default()
    };
    let ctrl_key = || Event::ModifiersChanged(ctrl);
    let hover = render(vec![Event::PointerMoved(pos), ctrl_key()], &mut action);
    let pos = hover
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == textures["globe"].id() => {
                Some(mesh.calc_bounds().center())
            }
            _ => None,
        })
        .unwrap_or(pos);
    render(
        vec![
            Event::PointerMoved(pos),
            ctrl_key(),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: ctrl,
            },
        ],
        &mut action,
    );
    render(
        vec![
            Event::PointerMoved(pos),
            ctrl_key(),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: ctrl,
            },
        ],
        &mut action,
    );
    assert!(
        matches!(&action, Some((0, PairAction::OpenSource(url))) if url == "not-a-url"),
        "Ctrl+click on a source must return OpenSource"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn wheel_up_stops_following_a_streaming_reply_without_earlier_pages() {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    conversation
        .pairs
        .push(Pair::new("Question", "Answer line.\n\n".repeat(40)));
    conversation.follow_bottom();
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |events| {
        let mut follow = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                let pending = PendingView {
                    regenerates: None,
                    question: "streaming question",
                    attachments: &[],
                    progress: "partial line\n",
                    notices: &[],
                    reasoning: None,
                };
                conversation.show(ui, &art, true, Some(pending), &mut caches, Lang::Zh);
                follow = conversation.follow;
            },
        );
        output.textures_delta.clear();
        follow
    };
    assert!(render(vec![]));
    assert!(
        !render(vec![
            Event::PointerMoved(egui::pos2(150., 130.)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0., 180.),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]),
        "wheel up must stop following while streaming"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn only_follow_shortcut_tracks_growth_and_completion() {
    for (icon, follows) in [("jump-bottom", false), ("jump-follow", true)] {
        exercise_stream_shortcut(icon, follows);
    }
}

fn exercise_stream_shortcut(shortcut: &str, follows: bool) {
    let ctx = egui::Context::default();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 340.));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut conversation = Conversation::default();
    conversation
        .pairs
        .push(Pair::new("Question", "Earlier answer\n\n".repeat(35)));
    let mut cache = CommonMarkCache::default();
    let mut mermaid = MermaidCache::default();
    let math = std::rc::Rc::new(crate::math::MathCache::default());
    let code = std::rc::Rc::new(crate::code_block::CodeHighlighter::new());
    let mut render = |conversation: &mut Conversation, progress: Option<&str>, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let mut favicons = crate::reply_meta::FaviconCache::default();
                let mut caches = MarkdownCaches {
                    markdown: &mut cache,
                    mermaid: &mut mermaid,
                    math: &math,
                    code: &code,
                    code_theme: Default::default(),
                    favicons: &mut favicons,
                };
                let pending = progress.map(|progress| PendingView {
                    regenerates: None,
                    question: "streaming question",
                    attachments: &[],
                    progress,
                    notices: &[],
                    reasoning: None,
                });
                conversation.show(ui, &art, true, pending, &mut caches, Lang::Zh);
            },
        );
        output.textures_delta.clear();
        output
    };
    let visible_icon = |output: &egui::FullOutput, name| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                let center = mesh.calc_bounds().center();
                shape.clip_rect.contains(center).then_some(center)
            }
            _ => None,
        })
    };
    let short = Some("First streamed line\n\n");
    let output = render(&mut conversation, short, vec![]);
    let pos = visible_icon(&output, shortcut).expect("shortcut above the input");
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    render(
        &mut conversation,
        short,
        vec![Event::PointerMoved(pos), button(true)],
    );
    render(&mut conversation, short, vec![button(false)]);
    assert_eq!(conversation.follow, follows);
    render(&mut conversation, short, vec![]);
    let output = render(&mut conversation, short, vec![]);
    assert!(
        visible_icon(&output, "loader-circle").is_some(),
        "both buttons jump immediately"
    );

    let long = format!(
        "{}Final line sentinel",
        "A streaming line of text.\n\n".repeat(60)
    );
    render(&mut conversation, Some(long.as_str()), vec![]);
    let output = render(&mut conversation, Some(long.as_str()), vec![]);
    assert_eq!(visible_icon(&output, "loader-circle").is_some(), follows);
    assert_eq!(conversation.follow, follows);

    conversation.append(Pair::new("streaming question", long.as_str()));
    render(&mut conversation, None, vec![]);
    let output = render(&mut conversation, None, vec![]);
    let final_line_visible = output.shapes.iter().any(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == "Final line sentinel" => {
            shape.clip_rect.intersects(text.visual_bounding_rect())
        }
        _ => false,
    });
    assert_eq!(
        final_line_visible, follows,
        "completion must respect the reading mode"
    );
    assert_eq!(conversation.follow, follows);
}
