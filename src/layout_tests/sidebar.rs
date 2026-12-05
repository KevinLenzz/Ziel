use super::super::*;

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
fn storage_notification_offers_a_confirmed_reset() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.storage_recovery = Some(session_ui::StorageRecovery {
        store: crate::session_store::memory(),
    });
    harness.status = Notice::StorageUnavailable("存储不可用：本次仅保存在内存中。测试".into());
    let lang = harness.book.language;
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
    {
        let mut render = |events| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    harness.flush_status(ui.ctx());
                    if let Some(action) = harness.toast_textures.show(ui.ctx(), &mut harness.toasts)
                    {
                        harness.handle_toast_action(action, ui.ctx());
                    }
                },
            );
            frame.textures_delta.clear();
            frame
        };
        for _ in 0..24 {
            render(vec![]);
        }
        let frame = render(vec![]);
        let action_text = i18n::t(lang, Key::StorageResetAction);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let update = frame
                .platform_output
                .accesskit_update
                .clone()
                .expect("accesskit is enabled");
            let action_node = update
                .nodes
                .iter()
                .map(|(_, node)| node)
                .find(|node| node.label() == Some(action_text))
                .expect("the delete action is exposed to assistive clients");
            assert_eq!(action_node.role(), egui::Role::Button);
            assert!(action_node.supports_action(egui::accesskit::Action::Click));
        }
        let action = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == action_text => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("storage toast should render its delete action");
        let pos = action.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos)]);
        render(vec![button(true)]);
        render(vec![button(false)]);
    }
    assert!(matches!(
        harness.controls.dialog,
        Some(Dialog::StorageReset)
    ));

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: screen.min,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    {
        let mut render_dialog = |events| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| harness.session_dialog(ui, &art),
            );
            frame.textures_delta.clear();
            frame
        };
        for _ in 0..3 {
            render_dialog(vec![]);
        }
        let frame = render_dialog(vec![]);
        let warning = i18n::t(lang, Key::StorageResetWarning);
        assert!(
            frame.shapes.iter().any(
                |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == warning)
            ),
            "the confirmation must warn that deletion cannot be undone"
        );
        let yes = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == i18n::t(lang, Key::StorageResetYes) =>
                {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("confirmation should show the yes button");
        let pos = yes.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render_dialog(vec![egui::Event::PointerMoved(pos)]);
        render_dialog(vec![button(true)]);
        render_dialog(vec![button(false)]);
    }
    assert!(
        harness.storage_recovery.is_none(),
        "confirming must consume the recovery handle"
    );
    assert!(matches!(
        &harness.status,
        Notice::Text(text) if text == i18n::t(lang, Key::StorageResetDone)
    ));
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
    for label in ["模型", "思考强度", "思考模式：关", "权限", "联网搜索：关"] {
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
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures["arrow-up-circle"].id() => {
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
        assert!(
            dragging
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
            if mesh.texture_id == textures["chevrons-right"].id()
                && mesh.calc_bounds().y_range().contains(y)
                && mesh.calc_bounds().left() > 180.))
        );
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
            let after =
                child_left(&dragged).expect("the workspace session stays painted during the swipe");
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
            swipe.target == ArchiveTarget::Sessions(vec![row]) && swipe.offset >= ARCHIVE_DISTANCE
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
    let visible = Rect::from_min_size(viewport.min, Vec2::new(SIDEBAR_WIDTH, viewport.height()));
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
