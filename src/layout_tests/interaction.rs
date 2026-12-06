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
fn composer_natural_height_reserves_skill_and_slash_rows() {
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
    let measure = |harness: &mut Harness| {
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
    let plain = measure(&mut harness);
    harness
        .controls
        .selected_skills
        .insert(thread, vec!["pane-control".into()]);
    let with_skill = measure(&mut harness);
    assert!(with_skill > plain);
    harness.draft = "/".into();
    harness.sync_slash();
    let with_slash = measure(&mut harness);
    assert!(with_slash > with_skill);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn slash_cards_render_commands_above_the_composer() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    harness.selected = 0;
    harness.draft = "/".into();
    harness.sync_slash();
    assert!(harness.slash_active());
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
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
        texts.iter().any(|text| text == "/compact"),
        "command cards must be visible: {texts:?}"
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
        pair.notices
            .iter()
            .any(|notice| { notice.kind == crate::attachment_flow::NoticeKind::ReplyInterrupted })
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
