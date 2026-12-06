use super::super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn click_cursor_respects_the_theme_and_specialized_widgets() {
    use egui::CursorIcon;

    for dark in [false, true] {
        let ctx = egui::Context::default();
        ctx.set_visuals(app_visuals(dark));
        let textures = load_art(&ctx, dark);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(dark),
            textures: &textures,
        };
        let mut draft = String::new();
        let mut render = |hover: Option<Pos2>| {
            let mut positions = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: hover.into_iter().map(egui::Event::PointerMoved).collect(),
                    ..Default::default()
                },
                |ui| {
                    let icon = art
                        .flow_button(ui, "click", "share", 24., "Share")
                        .rect
                        .center();
                    let button = ui.button("Copy").rect.center();
                    let disabled = ui
                        .add_enabled(false, egui::Button::new("Disabled"))
                        .rect
                        .center();
                    let link = ui.link("Download").rect.center();
                    let drag = ui
                        .allocate_response(Vec2::splat(24.), Sense::drag())
                        .on_hover_cursor(CursorIcon::Grab)
                        .rect
                        .center();
                    let edit = ui.text_edit_singleline(&mut draft).rect.center();
                    positions = Some((icon, button, disabled, link, drag, edit));
                },
            );
            output.textures_delta.clear();
            (positions.unwrap(), output.platform_output.cursor_icon)
        };
        let ((icon, button, disabled, link, drag, edit), _) = render(None::<Pos2>);
        for (pos, expected) in [
            (icon, CursorIcon::PointingHand),
            (button, CursorIcon::PointingHand),
            (disabled, CursorIcon::Default),
            (link, CursorIcon::PointingHand),
            (drag, CursorIcon::Grab),
            (edit, CursorIcon::Text),
        ] {
            assert_eq!(render(Some(pos)).1, expected);
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn splitting_in_four_directions_adds_focused_panes() {
    let mut panes = panes::PaneTree::conversation();
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
    for direction in [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ] {
        panes.record_focus(bounds, Pos2::ZERO, 1.);
        let before = panes.tab_count();
        assert!(panes.split_focused(direction, PaneContent::Diff, bounds));
        assert_eq!(panes.tab_count(), before + 1);
    }
    // A focused pane too small to keep two minimums refuses the split.
    let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(200., 200.));
    panes.record_focus(tiny, Pos2::ZERO, 1.);
    assert!(!panes.split_focused(Direction::Right, PaneContent::Diff, bounds));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn icon_hover_draws_an_immediate_outline_and_fades_in_relief_without_fill() {
    let ctx = egui::Context::default();
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let button = [20., 20., 24., 24.];
    let rect = art.rect(button);
    let render = |time, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                art.button(ui, "test", "mic", button, "Voice");
            },
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Rect(shape) if shape.rect.intersects(rect) => Some(shape),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(render(0., vec![]).is_empty());
    let first = render(0.05, vec![egui::Event::PointerMoved(rect.center())]);
    let final_frame = render(0.3, vec![]);
    for shapes in [&first, &final_frame] {
        assert!(
            shapes
                .iter()
                .all(|shape| shape.fill == Color32::TRANSPARENT)
        );
        assert!(shapes.iter().any(|shape| shape.rect == rect
            && shape.blur_width == 0.
            && shape.stroke.color == art.colors.ink
            && shape.corner_radius.nw > 0));
    }
    let alpha = |shapes: &[egui::epaint::RectShape]| -> u16 {
        shapes
            .iter()
            .filter(|shape| shape.blur_width > 0.)
            .map(|shape| u16::from(shape.stroke.color.a()))
            .sum()
    };
    assert_eq!(
        final_frame
            .iter()
            .filter(|shape| shape.blur_width > 0.)
            .count(),
        2
    );
    assert!(alpha(&first) < alpha(&final_frame));
    let exited = render(0.4, vec![egui::Event::PointerMoved(Pos2::ZERO)]);
    assert!(exited.iter().all(|shape| shape.blur_width > 0.));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sidebar_lock_shows_the_current_pin_state() {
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
    for (pinned, expected, unexpected) in [
        (false, "unlock-alt", "unlock"),
        (true, "unlock", "unlock-alt"),
    ] {
        harness.sidebar_pinned = pinned;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.horizontal(|ui| harness.profile_controls(ui, &art));
        });
        output.textures_delta.clear();
        let shows = |name| {
            output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id()))
        };
        assert!(shows(expected) && !shows(unexpected));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sidebar_footer_keeps_profile_controls_inside_narrow_sidebar() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    // Match the layout scale of a 560-pixel-wide window: the sidebar is
    // narrower here while the 36-point profile name keeps its font size.
    let scale = 0.68;
    let art = Art {
        origin: Pos2::ZERO,
        scale,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let sidebar = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIDEBAR_WIDTH * scale, 380.));
    let body = Rect::from_min_max(
        sidebar.min + Vec2::new(6., 0.),
        sidebar.max - Vec2::new(6., 0.),
    );
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(sidebar),
            ..Default::default()
        },
        |ui| {
            ui.set_clip_rect(sidebar);
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_min_size(body.size());
                harness.sidebar_footer(ui, &art);
            });
        },
    );
    output.textures_delta.clear();
    let image_rect = |name: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                let mut rect = Rect::NOTHING;
                for vertex in &mesh.vertices {
                    rect.extend_with(vertex.pos);
                }
                Some(rect)
            }
            _ => None,
        })
    };
    let lock = image_rect("unlock-alt").expect("footer draws the lock control");
    assert!(
        lock.max.x <= body.right() + 0.5,
        "lock {lock:?} escapes {body:?}"
    );
    let mut leftmost_control = f32::INFINITY;
    for name in ["more-horizontal", "sun", "sun-alt", "unlock", "unlock-alt"] {
        if let Some(rect) = image_rect(name) {
            assert!(
                rect.max.x <= body.right() + 0.5,
                "{name} {rect:?} escapes {body:?}"
            );
            leftmost_control = leftmost_control.min(rect.left());
        }
    }
    assert!(leftmost_control.is_finite(), "footer draws its controls");
    let label = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "User" => Some(text),
            _ => None,
        })
        .expect("footer draws the profile name");
    assert_eq!(label.galley.job.halign, egui::Align::Min);
    assert!(
        label.pos.x >= body.left() + 46. * scale,
        "name starts at {} before the avatar slot",
        label.pos.x
    );
    assert!(
        label.pos.x + label.galley.size().x <= leftmost_control - 4.,
        "name ends at {} but controls start at {leftmost_control}",
        label.pos.x + label.galley.size().x
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sidebar_reserves_space_throughout_the_slide() {
    let size = Vec2::new(950., 640.);
    let collapsed = WindowLayout::new(size, 0., 300.);
    let halfway = WindowLayout::new(size, 0.5, 300.);
    let expanded = WindowLayout::new(size, 1., 300.);
    assert_eq!(halfway.left, SIDEBAR_WIDTH / 2.);
    assert!(collapsed.chat_width() > halfway.chat_width());
    assert!(halfway.chat_width() > expanded.chat_width());
    assert_eq!(WindowLayout::new(size, 1., 0.).chat_right, size.x);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dock_panes_share_the_paper_background_and_clip_their_content() {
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
    // Diff is a repository-node view; select a repo session so the pane
    // paints its real placeholder while this test checks dock layout.
    let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = repo;
    // A configured root keeps the Diff pane in its real view; this path is not
    // a Git repo, so the pane shows the explicit read error. It is also a pure
    // path on wasm, where `temp_dir()` panics because there is no filesystem.
    harness.book.workspaces[1].root = Some(std::path::PathBuf::from("/workspace"));
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
    let render = |harness: &mut Harness| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, &art, bounds),
        );
        output.textures_delta.clear();
        output
    };
    // Warm-up frame resolves the dock's stored leaf rects.
    render(&mut harness);
    harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Diff, bounds)
    );
    let output = render(&mut harness);
    let glow = Color32::from_rgba_unmultiplied(154, 205, 50, 96);
    assert!(
        output
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
        if mesh.vertices.iter().any(|vertex| vertex.color == glow))),
        "the focused pane should keep its inward focus rim"
    );
    // The diff pane paints the app's paper background, not the sidebar gray.
    assert!(
        output
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Rect(fill)
        if fill.fill == art.colors.paper && fill.rect.width() < bounds.width()))
    );
    // Pane content is clipped to its own tab body so it cannot bleed into a neighbour.
    let diff_text = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Git Diff" => Some(shape.clip_rect),
            _ => None,
        })
        .expect("diff heading painted");
    assert!(diff_text.width() < bounds.width());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn diff_pane_hides_git_content_after_switching_to_chat() {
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
    let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = repo;
    // A configured root keeps the Diff pane in its real view; this path is not
    // a Git repo, so the pane shows the explicit read error. It is also a pure
    // path on wasm, where `temp_dir()` panics because there is no filesystem.
    harness.book.workspaces[1].root = Some(std::path::PathBuf::from("/workspace"));
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
    let render = |harness: &mut Harness| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, &art, bounds),
        );
        output.textures_delta.clear();
        output
    };
    render(&mut harness);
    harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Diff, bounds)
    );
    let text = |output: &egui::FullOutput| {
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
    assert!(text(&render(&mut harness)).contains("Git Diff"));
    // Switching to Chat keeps the tab but replaces Git content with a notice.
    harness.selected = 0;
    let chat = text(&render(&mut harness));
    assert!(chat.contains("Diff 视图仅用于 Git 仓库节点"), "{chat}");
    assert!(!chat.contains("Git Diff"), "{chat}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hovering_a_dock_separator_shows_the_os_resize_cursor() {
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
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
    let render = |harness: &mut Harness, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, &art, bounds),
        );
        output.textures_delta.clear();
        output
    };
    render(&mut harness, vec![]);
    harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Diff, bounds)
    );
    // A layout pass records the leaf viewports the cursor helper reads.
    render(&mut harness, vec![]);
    let output = render(
        &mut harness,
        vec![egui::Event::PointerMoved(Pos2::new(450., 300.))],
    );
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeColumn
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_dock_separator_drag_latches_formula_work_suppression() {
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
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
    let render = |harness: &mut Harness, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                harness.update_pane_resizing(ui.ctx(), art.scale);
                harness.paint_panes(ui, &art, bounds);
            },
        );
        output.textures_delta.clear();
    };
    render(&mut harness, vec![]);
    harness.panes.record_focus(bounds, Pos2::ZERO, 1.);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Diff, bounds)
    );
    render(&mut harness, vec![]);
    let pos = Pos2::new(450., 300.);
    let press = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    render(&mut harness, vec![egui::Event::PointerMoved(pos), press]);
    assert!(
        harness.pane_resizing,
        "pressing a dock separator must suppress formula overlays/work"
    );
    let release = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    };
    render(&mut harness, vec![release]);
    assert!(!harness.pane_resizing, "releasing must resume formula work");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn overflowing_tab_keeps_body_top_fixed_when_dragging_separator() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let provider = &mut harness.book.voice_providers[0];
    provider.name = "OpenAI Whisper transcription adapter for narrow panes".into();
    let content = PaneContent::AdapterScript(adapter_editor::AdapterScript::Voice(provider.id));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 600.));
    let render = |harness: &mut Harness, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, &art, bounds),
        );
        output.textures_delta.clear();
    };
    render(&mut harness, vec![]);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, content.clone(), bounds)
    );
    let leaf_layout = |harness: &mut Harness| {
        let dock = harness.panes.take_dock();
        let path = dock
            .iter_all_tabs()
            .find(|(_, pane)| pane.content == content)
            .expect("speech adapter tab")
            .0;
        let leaf = dock[path.node_path()].get_leaf().expect("editor leaf");
        let layout = (leaf.viewport, leaf.scroll);
        harness.panes.put_dock(dock);
        layout
    };
    render(&mut harness, vec![]);
    let (wide, _) = leaf_layout(&mut harness);
    assert!(
        (wide.top() - art.tab_bar_height()).abs() <= 1.,
        "tab starts without overflow"
    );
    let seam = egui::pos2(wide.left() - 3., bounds.center().y);
    let narrow_seam = egui::pos2(1030., seam.y);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    render(&mut harness, vec![egui::Event::PointerMoved(seam)]);
    render(&mut harness, vec![button(seam, true)]);
    render(&mut harness, vec![egui::Event::PointerMoved(narrow_seam)]);
    // egui_dock applies the updated split fraction on the next layout pass.
    render(&mut harness, vec![]);
    let (narrow, _) = leaf_layout(&mut harness);
    assert!(
        narrow.width() < 250.,
        "the divider must narrow the editor: {narrow:?}"
    );
    assert_eq!(
        wide.top(),
        narrow.top(),
        "tab overflow must not push the pane body down"
    );
    render(&mut harness, vec![button(narrow_seam, false)]);
    assert_eq!(wide.top(), leaf_layout(&mut harness).0.top());

    // Overflow still scrolls within the tab row (including access to its close button).
    let tab_pos = egui::pos2(narrow.center().x, art.tab_bar_height() / 2.);
    render(&mut harness, vec![egui::Event::PointerMoved(tab_pos)]);
    render(
        &mut harness,
        vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -120.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let (scrolled, offset) = leaf_layout(&mut harness);
    assert!(
        offset < 0.,
        "the overflowing tab row must remain scrollable"
    );
    assert_eq!(wide.top(), scrolled.top());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn split_button_opens_view_picker_and_closable_panes_show_x() {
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
    // The view picker only offers Diff for a Git repository node.
    let node = harness.book.add_node(1, "Repo", "repo", "p", true).unwrap();
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let repo = harness.book.create(1, Some(node), "repo".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = repo;
    harness.book.workspaces[1].root = Some(std::path::PathBuf::from("/workspace"));
    let size = Vec2::new(950., 640.);
    let bounds = Rect::from_min_size(Pos2::ZERO, size);
    let render = |harness: &mut Harness, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                harness.paint_panes(ui, &art, bounds);
                harness.main_view_actions(ui, &art, size);
            },
        );
        output.textures_delta.clear();
        output
    };
    // Warm-up frame establishes pane bounds and the dock's leaf rects.
    let first = render(&mut harness, vec![]);
    assert!(!harness.panes.can_close(1));
    assert_eq!(harness.panes.tab_count(), 1);
    let columns = first
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == textures["columns"].id() => {
                Some(mesh.calc_bounds().center())
            }
            _ => None,
        })
        .expect("columns button painted");
    let press = |pressed| egui::Event::PointerButton {
        pos: columns,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(
        &mut harness,
        vec![egui::Event::PointerMoved(columns), press(true)],
    );
    render(&mut harness, vec![press(false)]);
    assert!(
        !egui::Popup::is_any_open(&ctx),
        "left-click must not pop a menu"
    );
    assert_eq!(
        harness.panes.tab_count(),
        1,
        "a split waits for the view picker instead of assuming Diff"
    );
    // Drive the action the picker returns once a view is chosen.
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Diff, harness.pane_bounds),
        "a split should succeed once a view is picked"
    );
    let work = harness.panes.focused_id().expect("focused work pane");
    assert!(harness.panes.can_close(work));
    assert!(!harness.panes.can_close(1));
    let split = render(&mut harness, vec![]);
    assert!(
        split.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Git Diff")),
        "the new pane should render the chosen diff view"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn clicking_the_split_toolbar_background_does_not_focus_the_pane_beneath() {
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
    let bounds = Rect::from_min_size(Pos2::ZERO, size);
    let render = |harness: &mut Harness, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                harness.paint_panes(ui, &art, bounds);
                // Mirror `show_workspace`: the split toolbar is a foreground
                // Area positioned over its own rect, so clicks on its
                // background must hit-test to that layer, not the dock.
                let toolbar = art.rect(split_toolbar_bounds(size));
                egui::Area::new(egui::Id::unique("main-view-actions"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(toolbar.min)
                    .show(&ctx, |ui| harness.main_view_actions(ui, &art, size));
            },
        );
        output.textures_delta.clear();
    };
    // Warm up so the dock records leaf rects and the Area registers its rect.
    render(&mut harness, vec![]);
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Files, bounds),
        "the dock should split into conversation | files"
    );
    assert!(harness.panes.focus(1), "focus the conversation pane");
    render(&mut harness, vec![]);
    render(&mut harness, vec![]);
    let focused_is_conversation = |harness: &Harness| {
        harness
            .panes
            .layout()
            .into_iter()
            .find(|leaf| leaf.focused)
            .is_some_and(|leaf| leaf.tabs.iter().any(|tab| tab.content.is_conversation()))
    };
    assert!(
        focused_is_conversation(&harness),
        "precondition: the conversation pane starts focused"
    );
    // A point in the toolbar's rounded background, between the two buttons
    // and over the body of the top-right pane.
    let point = Pos2::new(size.x - 61. + 23., 52.);
    let press = |pressed| egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(
        &mut harness,
        vec![egui::Event::PointerMoved(point), press(true)],
    );
    render(&mut harness, vec![press(false)]);
    assert!(
        focused_is_conversation(&harness),
        "clicking the split toolbar background must not focus the pane underneath"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn secondary_click_events_reach_egui_widgets() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 200.));
    let center = std::cell::Cell::new(Pos2::ZERO);
    let secondary = std::cell::Cell::new(false);
    let render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.button("target");
                center.set(response.rect.center());
                secondary.set(secondary.get() || response.secondary_clicked());
            },
        );
        output.textures_delta.clear();
    };
    render(vec![]);
    let pos = center.get();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![egui::Event::PointerMoved(pos), press(true)]);
    render(vec![press(false)]);
    assert!(
        secondary.get(),
        "secondary click should be observed by a button"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn files_view_renders_a_tree_and_markdown_view_renders_headings() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let root = std::env::temp_dir().join(format!("ziel-md-view-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("README.md"), "# Title\n\nBody text").unwrap();
    std::fs::write(root.join("src/lib.rs"), "fn main() {}").unwrap();
    harness.book.workspaces.push(sessions::Workspace {
        title: "Docs".into(),
        root: Some(root.clone()),
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    });
    let workspace = harness.book.workspaces.len() - 1;
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let index = harness
        .book
        .create(workspace, None, "Docs".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = index;
    // This test asserts nested rows, so start fully expanded.
    harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    // The tree view measures its viewport on the first frame.
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    output.textures_delta.clear();
    output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    output.textures_delta.clear();
    let texts: Vec<&str> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    for expected in ["README.md", "src", "lib.rs"] {
        assert!(
            texts.contains(&expected),
            "tree is missing {expected}: {texts:?}"
        );
    }
    drop(texts);
    let readme = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "README.md" => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("README.md row");
    let pos = readme.center();

    // The tree's secondary click opens the app-styled file menu.
    let secondary = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(pos), secondary(true)],
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    // `Harness::ui` captures the secondary click before the tree consumes it.
    harness.tree_context_click = Some(pos);
    let mut menu = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![secondary(false)],
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    menu.textures_delta.clear();
    // A popup's first frame reserves its position; its contents draw next frame.
    let mut menu = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    menu.textures_delta.clear();
    let open = menu
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "打开" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("file context menu offers Open");
    let primary = |pressed| egui::Event::PointerButton {
        pos: open,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(open), primary(true)],
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![primary(false)],
            ..Default::default()
        },
        |ui| harness.paint_files(ui, &art, screen, 1),
    );
    assert_eq!(
        harness.pending_view,
        Some(PaneContent::Markdown(root.join("README.md"))),
        "the file context menu Open action should request a Markdown view"
    );
    harness.pending_view = None;

    harness.open_workspace_file("README.md");
    let expected = root.join("README.md");
    assert_eq!(
        harness.pending_view,
        Some(PaneContent::Markdown(expected.clone()))
    );
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.paint_markdown(ui, &art, screen, &expected),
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
        texts.iter().any(|text| text == "Title"),
        "markdown heading missing: {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "Body text"),
        "markdown body missing: {texts:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn set_all_open_marks_every_folder() {
    let leaf = |name: &str, path: &str| file_tree::FileNode {
        name: name.into(),
        path: path.into(),
        is_dir: false,
        children: Vec::new(),
    };
    let tree = file_tree::FileNode {
        name: String::new(),
        path: String::new(),
        is_dir: true,
        children: vec![file_tree::FileNode {
            name: "alpha".into(),
            path: "alpha".into(),
            is_dir: true,
            children: vec![
                file_tree::FileNode {
                    name: "nested".into(),
                    path: "alpha/nested".into(),
                    is_dir: true,
                    children: vec![leaf("deep.txt", "alpha/nested/deep.txt")],
                },
                leaf("one.txt", "alpha/one.txt"),
            ],
        }],
    };
    let mut state = egui_ltreeview::TreeViewState::<String>::default();
    set_all_open(&tree, &mut state, true);
    assert_eq!(state.is_open(&"alpha".to_owned()), Some(true));
    assert_eq!(state.is_open(&"alpha/nested".to_owned()), Some(true));
    set_all_open(&tree, &mut state, false);
    assert_eq!(state.is_open(&"alpha".to_owned()), Some(false));
    assert_eq!(state.is_open(&"alpha/nested".to_owned()), Some(false));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn file_tree_default_expansion_controls_new_trees() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root =
        std::env::temp_dir().join(format!("ziel-file-default-{}-{serial}", std::process::id()));
    std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
    std::fs::create_dir_all(root.join("beta")).unwrap();
    std::fs::write(root.join("alpha/nested/deep.txt"), "").unwrap();
    std::fs::write(root.join("beta/two.txt"), "").unwrap();

    harness.book.workspaces.push(sessions::Workspace {
        title: "Docs".into(),
        root: Some(root.clone()),
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    });
    let workspace = harness.book.workspaces.len() - 1;
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let index = harness
        .book
        .create(workspace, None, "Docs".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = index;

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    let texts = |harness: &mut Harness| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            // The first frame measures the tree viewport.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| harness.paint_files(ui, &art, screen, 1),
            );
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
        }
        texts
    };

    harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;
    let expanded = texts(&mut harness);
    for name in ["alpha", "nested", "deep.txt", "beta", "two.txt"] {
        assert!(
            expanded.iter().any(|text| text == name),
            "expanded tree is missing {name}: {expanded:?}"
        );
    }

    harness.book.file_tree_default = file_tree::FileTreeDefault::Collapsed;
    harness.controls.file_tree_states.clear();
    let collapsed = texts(&mut harness);
    for name in ["alpha", "beta"] {
        assert!(
            collapsed.iter().any(|text| text == name),
            "collapsed tree is missing root folder {name}: {collapsed:?}"
        );
    }
    for name in ["nested", "deep.txt", "two.txt"] {
        assert!(
            !collapsed.iter().any(|text| text == name),
            "collapsed tree must hide {name}: {collapsed:?}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn opening_a_text_file_requests_an_editor_pane() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root =
        std::env::temp_dir().join(format!("ziel-editor-open-{}-{serial}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("README.md"), "# Title\n").unwrap();
    harness.book.workspaces.push(sessions::Workspace {
        title: "Code".into(),
        root: Some(root.clone()),
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    });
    let workspace = harness.book.workspaces.len() - 1;
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let index = harness
        .book
        .create(workspace, None, "Code".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = index;

    harness.open_workspace_file("src/main.rs");
    assert_eq!(
        harness.pending_view,
        Some(PaneContent::Editor(root.join("src/main.rs")))
    );
    harness.pending_view = None;
    harness.open_workspace_file("README.md");
    assert_eq!(
        harness.pending_view,
        Some(PaneContent::Markdown(root.join("README.md")))
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A collapsed folder must not swallow the following siblings: `egui_ltreeview`
/// keeps every directory on its builder stack, so `close_dir` is mandatory even
/// when `node()` reports the folder as closed. Regression for root folders being
/// nested under the first folder.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn files_view_keeps_root_siblings_after_a_collapsed_nested_folder() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ziel-file-siblings-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
    std::fs::create_dir_all(root.join("beta")).unwrap();
    std::fs::write(root.join("alpha/one.rs"), "").unwrap();
    std::fs::write(root.join("beta/two.rs"), "").unwrap();
    std::fs::write(root.join("README.md"), "").unwrap();

    harness.book.workspaces.push(sessions::Workspace {
        title: "Docs".into(),
        root: Some(root.clone()),
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    });
    let workspace = harness.book.workspaces.len() - 1;
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let index = harness
        .book
        .create(workspace, None, "Docs".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = index;
    // This test renders nested rows, so start with every folder open.
    harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    let mut rows = Vec::new();
    for _ in 0..2 {
        // The tree view measures its viewport on the first frame.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, 1),
        );
        output.textures_delta.clear();
        rows = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.visual_bounding_rect().left(),
                )),
                _ => None,
            })
            .collect();
    }
    let left = |name: &str| {
        rows.iter()
            .find(|(text, _)| text == name)
            .map(|(_, left)| *left)
            .unwrap_or_else(|| panic!("{name} is missing: {rows:?}"))
    };
    for name in ["alpha", "nested", "one.rs", "beta", "two.rs", "README.md"] {
        left(name);
    }
    assert!(
        (left("alpha") - left("beta")).abs() < 0.5,
        "beta must stay a root sibling of alpha, got {rows:?}"
    );
    // File rows sit a couple of pixels left of folder rows because the
    // chevron column is not drawn for leaves; both are still root-level.
    assert!(
        left("README.md") < left("alpha"),
        "root files stay on the root indent, got {rows:?}"
    );
    assert!(
        left("nested") > left("alpha") && left("two.rs") > left("beta"),
        "children must nest under their own folder, got {rows:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Every Files tab (different panes, and different tabs inside one pane)
/// owns its expansion state. Regression for one tree state shared by the
/// whole workspace root: collapsing a folder in one Files view also hid it
/// in every other Files view.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn files_tabs_keep_independent_expansion_state() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ziel-file-independent-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "fn main() {}").unwrap();
    std::fs::write(root.join("README.md"), "# Title").unwrap();

    harness.book.workspaces.push(sessions::Workspace {
        title: "Docs".into(),
        root: Some(root.clone()),
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    });
    let workspace = harness.book.workspaces.len() - 1;
    let id = harness.book.reserve(&mut *harness.store).unwrap();
    let index = harness
        .book
        .create(workspace, None, "Docs".into(), id, None);
    harness.conversations.push(Conversation::default());
    harness.selected = index;
    harness.book.file_tree_default = file_tree::FileTreeDefault::Expanded;

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    let thread = harness.book.sessions[index].thread().id;
    let texts = |harness: &mut Harness, pane: u64| -> Vec<String> {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_files(ui, &art, screen, pane),
        );
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    };
    let has = |names: &[String], needle: &str| names.iter().any(|name| name == needle);

    // Two warm-up frames so the tree measures its viewport and its state is
    // materialized in the map.
    texts(&mut harness, 1);
    let first = texts(&mut harness, 1);
    assert!(has(&first, "lib.rs"), "tab 1 starts expanded: {first:?}");

    // Collapse every folder in tab 1 only.
    {
        let tree = harness.controls.file_trees[&root].as_ref().unwrap().clone();
        let state = harness
            .controls
            .file_tree_states
            .get_mut(&(thread, 1))
            .expect("tab 1 state is stored");
        set_all_open(&tree, state, false);
    }
    let collapsed = texts(&mut harness, 1);
    assert!(
        !has(&collapsed, "lib.rs"),
        "collapsing tab 1 hides its nested file: {collapsed:?}"
    );

    // A second Files tab keeps the Expanded default; a shared state would
    // inherit tab 1's explicit collapse and hide `lib.rs` here too. The
    // first frame only measures the new tab's viewport.
    texts(&mut harness, 2);
    let second = texts(&mut harness, 2);
    assert!(
        has(&second, "lib.rs"),
        "tab 2 must not inherit tab 1's collapse: {second:?}"
    );

    // Rendering the other tab must not have rewritten tab 1's state.
    texts(&mut harness, 1);
    let again = texts(&mut harness, 1);
    assert!(
        !has(&again, "lib.rs"),
        "tab 1 keeps its own collapse after tab 2 renders: {again:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Collapsing a folder through the tree state (what clicking its chevron
/// does) must leave its siblings visible. The builder stack must be closed
/// for closed directories too.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn collapsing_a_root_folder_keeps_its_siblings_visible() {
    let ctx = egui::Context::default();
    let serial = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "ziel-file-collapse-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
    std::fs::create_dir_all(root.join("beta")).unwrap();
    std::fs::write(root.join("alpha/one.txt"), "").unwrap();
    std::fs::write(root.join("alpha/nested/deep.txt"), "").unwrap();
    std::fs::write(root.join("beta/two.txt"), "").unwrap();
    std::fs::write(root.join("README.md"), "").unwrap();
    let tree = file_tree::scan(&root).expect("scan");

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let mut state = egui_ltreeview::TreeViewState::<String>::default();
    state.set_openness("alpha".to_owned(), false);
    let rows = std::cell::RefCell::new(Vec::<(Rect, String)>::new());
    let a11y_rows = std::cell::RefCell::new(Vec::<A11yTreeRow>::new());
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    for _ in 0..2 {
        // The first frame measures the viewport before rows are drawn.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let tree_ctx = TreeCtx {
                    art: &art,
                    rows: &rows,
                    a11y_rows: &a11y_rows,
                    default_open: file_tree::FileTreeDefault::Expanded,
                };
                let id = ui.make_persistent_id("file-tree-collapse-test");
                let _ = egui_ltreeview::TreeView::new(id).show_state(ui, &mut state, |builder| {
                    show_file_tree(&tree, builder, &tree_ctx, 0)
                });
            },
        );
        output.textures_delta.clear();
    }
    let rows = rows.borrow();
    let paths: Vec<&str> = rows.iter().map(|(_, path)| path.as_str()).collect();
    assert!(paths.contains(&"beta/two.txt"), "got {paths:?}");
    assert!(paths.contains(&"README.md"), "got {paths:?}");
    assert!(
        !paths.contains(&"alpha/one.txt") && !paths.contains(&"alpha/nested/deep.txt"),
        "a collapsed folder must hide its children: {paths:?}"
    );
    let accessible = a11y_rows.borrow();
    let alpha = accessible
        .iter()
        .find(|row| row.path == "alpha")
        .expect("collapsed directory has an accessibility row");
    assert!(alpha.is_dir && !alpha.open);
    assert_eq!(alpha.depth, 0);
    let two = accessible
        .iter()
        .find(|row| row.path == "beta/two.txt")
        .expect("file has an accessibility row");
    assert!(!two.is_dir && two.depth == 1);
    assert!(
        accessible.iter().all(|row| row.path != "alpha/one.txt"),
        "hidden children must not be exposed to accessibility: {accessible:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn markdown_pane_rasterizes_a_mermaid_fence_instead_of_showing_source() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let path = std::env::temp_dir().join(format!("ziel-mermaid-pane-{}.md", std::process::id()));
    harness.markdown_docs.insert(
        path.clone(),
        Ok(
            "# Diagram\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```mermaid\ngraph TD\nA-->B\n```\n"
                .into(),
        ),
    );
    let textures = load_art(&ctx, false);
    let known: std::collections::HashSet<_> =
        textures.values().map(|texture| texture.id()).collect();
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480., 600.));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.paint_markdown(ui, &art, screen, &path),
    );
    fn textured(shape: &egui::Shape) -> Option<egui::TextureId> {
        match shape {
            egui::Shape::Rect(rect) => rect.brush.as_ref().map(|brush| brush.fill_texture_id),
            egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(textured),
            _ => None,
        }
    }
    let mermaid = output
        .shapes
        .iter()
        .filter_map(|shape| textured(&shape.shape))
        .find(|texture| !known.contains(texture))
        .expect("the mermaid fence should be drawn as a textured rect");
    let raster = output
        .textures_delta
        .set
        .get(&mermaid)
        .and_then(|deltas| deltas.first())
        .map(|delta| delta.image.size())
        .expect("the image should use the new raster texture");
    assert!(
        raster[0] > 100 && raster[1] > 100,
        "unexpected raster size {raster:?}"
    );
    output.textures_delta.clear();
    let texts: Vec<&str> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"Diagram"), "heading missing: {texts:?}");
    assert!(
        !texts.iter().any(|text| text.contains("graph TD")),
        "the diagram source leaked into a code block: {texts:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn markdown_pane_renders_inline_math() {
    let ctx = egui::Context::default();
    let mut harness = Harness::new(&ctx);
    let path = PathBuf::from("math-pane-test.md");
    harness
        .markdown_docs
        .insert(path.clone(), Ok("# Math\n\n$E=mc^2$\n".into()));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 480.));
    for _ in 0..2 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| harness.paint_markdown(ui, &art, screen, &path),
        );
        output.textures_delta.clear();
    }
    assert!(
        harness.math.layout_call_count() >= 1,
        "the Markdown pane should route inline math through the math cache"
    );
}
