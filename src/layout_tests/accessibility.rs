use super::super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn split_picker_opens_a_browser_tab_via_accesskit() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    let lang = harness.book.language;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    harness.pane_bounds = bounds;
    harness.controls.dialog = Some(session_ui::Dialog::PickView {
        direction: Direction::Right,
    });
    let mut draw = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.session_dialog(ui, &art),
        );
        output.textures_delta.clear();
        output
    };
    draw(vec![]);
    let output = draw(vec![]);
    let nodes = output.platform_output.accesskit_update.unwrap().nodes;
    let (target_node, button) = nodes
        .iter()
        .find(|(_, node)| node.label() == Some(i18n::t(lang, Key::ViewBrowser)))
        .expect("the view picker exposes Browser");
    assert!(button.supports_action(egui::accesskit::Action::Click));
    draw(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: *target_node,
            data: None,
        },
    )]);
    let tab = harness.panes.focused_id().unwrap();
    assert_eq!(harness.panes.content_of(tab), Some(PaneContent::Browser));
    let report = harness.run_pane_action(pane_control::Action::List).unwrap();
    assert!(report.contains(&format!("id={tab} view=browser")));
    assert!(
        harness
            .run_pane_action(pane_control::Action::Read {
                pane: Some(tab),
                max_chars: 1000,
            })
            .is_err()
    );
}

/// The terminal content menu must consume the secondary click before
/// egui_xterm sees it, stay open across frames (a one-frame popup cannot be
/// clicked), and hand off to the per-pane connection dialog.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn terminal_content_menu_survives_frames_and_opens_settings() {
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
            .split_focused(Direction::Right, PaneContent::Terminal, bounds)
    );
    let tab_id = harness.panes.focused_id().expect("terminal tab is focused");
    render(&mut harness, vec![]);
    let pos = harness
        .terminal_pane_rects
        .iter()
        .find(|(id, _)| *id == tab_id)
        .map(|(_, rect)| rect.center())
        .expect("terminal body is drawn");
    let secondary = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut raw = egui::RawInput {
        screen_rect: Some(bounds),
        events: vec![
            egui::Event::PointerMoved(pos),
            secondary(true),
            secondary(false),
        ],
        ..Default::default()
    };
    harness.capture_terminal_context_click(&mut raw);
    assert_eq!(harness.terminal_context_click, Some((tab_id, pos)));
    assert_eq!(
        raw.events.len(),
        1,
        "only the pointer move may reach egui_xterm"
    );

    let lang = harness.book.language;
    let label_of = |output: &egui::FullOutput, label: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
    };
    let settings_label = i18n::t(lang, Key::TerminalMenuSettings);
    // The popup spends its first frame measuring its size; the rows show up
    // on the next frame. What matters is that the menu survives the frame
    // that owned the click instead of being rebuilt for one frame only.
    render(&mut harness, raw.events);
    let second = render(&mut harness, vec![]);
    let row = label_of(&second, settings_label)
        .expect("the terminal menu is painted after the click frame");
    let third = render(&mut harness, vec![]);
    assert!(
        label_of(&third, settings_label).is_some(),
        "the terminal menu closed on the following frame"
    );

    let primary = |pressed| egui::Event::PointerButton {
        pos: row.center(),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(
        &mut harness,
        vec![egui::Event::PointerMoved(row.center()), primary(true)],
    );
    render(&mut harness, vec![primary(false)]);
    assert_eq!(harness.terminal_settings, Some(tab_id));
    assert_eq!(harness.terminal_context_click, None);
    // Seed a remote draft so both targets show the gateway fields (on
    // native the default draft points at the local PTY).
    harness.terminal_drafts.insert(
        tab_id,
        terminal::Draft {
            remote: true,
            ..Default::default()
        },
    );

    let modal_frame = |harness: &mut Harness, events| {
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.terminal_settings_modal(ui, &art),
        );
        frame.textures_delta.clear();
        frame
    };
    let title = i18n::t(lang, Key::TerminalSettingsTitle);
    let mut modal = None;
    for _ in 0..3 {
        modal = Some(modal_frame(&mut harness, vec![]));
    }
    let modal = modal.expect("frames rendered");
    assert!(
        label_of(&modal, title).is_some(),
        "the connection dialog did not open"
    );

    // Edit the URL, cancel, and reopen: the draft is stored in the harness
    // and edited in place, so the next open must show the typed value.
    let hint = label_of(&modal, "wss://host/pty").expect("gateway URL field");
    let url_pos = hint.center();
    let click_at = |pos: Pos2, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    modal_frame(
        &mut harness,
        vec![egui::Event::PointerMoved(url_pos), click_at(url_pos, true)],
    );
    modal_frame(&mut harness, vec![click_at(url_pos, false)]);
    modal_frame(
        &mut harness,
        vec![egui::Event::Text("wss://example.test/pty".into())],
    );
    assert_eq!(
        harness.terminal_drafts[&tab_id].url, "wss://example.test/pty",
        "typing into the dialog must update the stored draft"
    );

    let latest = modal_frame(&mut harness, vec![]);
    let cancel =
        label_of(&latest, i18n::t(lang, Key::TerminalGatewayCancel)).expect("cancel button");
    let cancel_pos = cancel.center();
    modal_frame(
        &mut harness,
        vec![
            egui::Event::PointerMoved(cancel_pos),
            click_at(cancel_pos, true),
        ],
    );
    modal_frame(&mut harness, vec![click_at(cancel_pos, false)]);
    assert_eq!(harness.terminal_settings, None, "cancel closes the dialog");
    assert_eq!(
        harness.terminal_drafts[&tab_id].url, "wss://example.test/pty",
        "cancel keeps the draft for the next open"
    );

    harness.terminal_settings = Some(tab_id);
    let mut reopened = None;
    for _ in 0..3 {
        reopened = Some(modal_frame(&mut harness, vec![]));
    }
    let reopened = reopened.expect("frames rendered");
    assert!(
        label_of(&reopened, "wss://example.test/pty").is_some(),
        "reopening the dialog must restore the typed URL"
    );
}

/// The marquee offset comes from wall-clock time, so a hovered overflowing
/// title only advances when the UI draws a frame. This guards the stationary-
/// pointer bug: the sidebar must keep scheduling frames while it scrolls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hovering_an_overflowing_session_title_keeps_requesting_frames() {
    let ctx = egui::Context::default();
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 80.));
    let frame = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(120., 24.));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter().with_clip_rect(frame);
            art.sidebar_row_title_marquee(
                &painter,
                ui.make_persistent_id("marquee-test"),
                frame,
                "a session title long enough to overflow the row",
                true,
                1.0,
            );
        },
    );
    output.textures_delta.clear();
    let delay = output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(std::time::Duration::MAX, |viewport| viewport.repaint_delay);
    assert!(
        delay <= std::time::Duration::from_millis(16),
        "hovered marquee must keep scheduling frames, got {delay:?}"
    );
}

/// A fresh hover must restart the strip at its initial position; only a
/// continued hover keeps advancing from the recorded start time.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn overflowing_titles_restart_the_marquee_on_each_hover() {
    let ctx = egui::Context::default();
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 80.));
    let frame = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(120., 24.));
    let id = egui::Id::unique("marquee-restart-test");
    let render = |hovered: bool, time: f64| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                art.sidebar_row_title_marquee(
                    &ui.painter().with_clip_rect(frame),
                    id,
                    frame,
                    "a session title long enough to overflow the row",
                    hovered,
                    time,
                );
            },
        );
        output.textures_delta.clear();
    };
    let start = || ctx.data(|data| data.get_temp::<f64>(id.with("marquee-start")));
    render(true, 1.0);
    assert_eq!(start(), Some(1.0));
    render(true, 1.5);
    assert_eq!(start(), Some(1.0), "continued hover keeps the same start");
    render(false, 1.8);
    assert_eq!(start(), None, "leaving the row clears the marquee start");
    render(true, 2.0);
    assert_eq!(start(), Some(2.0), "a new hover starts from offset zero");
}

/// The UI font setting is absolute: `roomy_style` still scales spacing with
/// the window, but never the text, so narrowing the window must not shrink
/// either the app type or the math cache's body size.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ui_font_size_ignores_the_window_scale() {
    let mut style = egui::Style::default();
    let font_scale = crate::theme::ui_font_scale(20.);
    crate::theme::text_styles(&mut style, font_scale);
    crate::roomy_style(&mut style, 0.68);
    assert_eq!(style.text_styles[&egui::TextStyle::Body].size, 20.);
    assert_eq!(style.text_styles[&egui::TextStyle::Button].size, 20.);
    assert_eq!(style.text_styles[&egui::TextStyle::Heading].size, 26.25);
    assert_eq!(style.text_styles[&egui::TextStyle::Small].size, 15.);
    assert_eq!(style.text_styles[&egui::TextStyle::Monospace].size, 17.5);
    assert!((style.spacing.item_spacing.x - 6.8).abs() < 1e-4);
    assert_eq!(answer_body_size(font_scale), 20.);
}

/// A collapsed sidebar must expose a semantic way to open it: agents and
/// screen-reader users cannot hover the native trigger strip.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn collapsed_sidebar_exposes_an_accessible_open_button() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.sidebar_pinned = false;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let size = Vec2::new(950., 700.);
    let bounds = Rect::from_min_size(Pos2::ZERO, size);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| harness.show_workspace(ui, &art, bounds, size),
    );
    output.textures_delta.clear();
    let update = output
        .platform_output
        .accesskit_update
        .expect("accesskit is enabled");
    let open = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.label() == Some("展开侧边栏"))
        .expect("collapsed sidebar has an accessible open button");
    assert_eq!(open.role(), egui::Role::Button);
    assert!(open.supports_action(egui::accesskit::Action::Click));
    let request = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: Id::unique("sidebar-open-a11y").accesskit_id(),
        data: None,
    });
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![request],
            ..Default::default()
        },
        |ui| harness.show_workspace(ui, &art, bounds, size),
    );
    output.textures_delta.clear();
    assert!(
        harness.sidebar_pinned,
        "activating the open button pins the sidebar"
    );
}

/// The custom-painted sidebar and composer must be present in the
/// AccessKit tree, not just visually drawn. This is the contract external
/// agent tools rely on when they walk the AT-SPI / UI Automation tree.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn custom_sidebar_and_composer_reach_the_accesskit_tree() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    let mut sidebar = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.sidebar(ui, &art),
    );
    sidebar.textures_delta.clear();
    let update = sidebar
        .platform_output
        .accesskit_update
        .expect("accesskit is enabled");
    let find = |label: &str| {
        update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some(label) || node.value() == Some(label))
            .unwrap_or_else(|| panic!("missing accessibility node {label:?}"))
    };
    let workspace = find("Workspace");
    assert_eq!(workspace.role(), egui::Role::DisclosureTriangle);
    assert_eq!(workspace.is_expanded(), Some(true));
    assert!(workspace.supports_action(egui::accesskit::Action::Expand));
    assert!(workspace.supports_action(egui::accesskit::Action::Collapse));
    let chat = find("Chat");
    assert_eq!(chat.role(), egui::Role::DisclosureTriangle);
    let session = harness
        .book
        .sessions
        .iter()
        .find(|session| session.is_chat() && !session.archived)
        .expect("demo chat session");
    let row = find(&session.title);
    assert_eq!(row.role(), egui::Role::TreeItem);
    assert_eq!(row.level(), Some(1));

    let mut chat = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| harness.chat(ui, &art, WindowLayout::new(screen.size(), 0., 0.)),
    );
    chat.textures_delta.clear();
    let update = chat
        .platform_output
        .accesskit_update
        .expect("accesskit is enabled");
    let composer = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.label() == Some("消息输入框"))
        .expect("composer text input is named");
    assert!(
        matches!(
            composer.role(),
            egui::Role::TextInput | egui::Role::MultilineTextInput
        ),
        "composer must be an editable text role"
    );
    assert!(
        composer.supports_action(egui::accesskit::Action::SetValue),
        "agents must be able to set the composer text"
    );
    let mute = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.label() == Some("切换会话提示音"))
        .expect("mute toggle is exposed");
    assert_eq!(mute.role(), egui::Role::CheckBox);
    assert_eq!(mute.toggled(), Some(egui::accesskit::Toggled::True));
    let send = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| {
            node.role() == egui::Role::Button
                && node.label().is_some_and(|label| label.starts_with("发送"))
        })
        .expect("send button is exposed");
    assert!(send.is_disabled(), "an empty draft cannot be sent");
}

/// The file tree comes from `egui_ltreeview`, which has no AccessKit rows.
/// The overlay must expose roles/states and turn semantic requests into the
/// same open/toggle actions as pointer clicks.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_tree_rows_expose_roles_states_and_semantic_actions() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let tree_id = Id::unique("a11y-file-tree-test");
    let rows = [
        A11yTreeRow {
            rect: Rect::from_min_size(Pos2::new(10., 10.), Vec2::new(300., 22.)),
            path: "src".into(),
            label: "src".into(),
            is_dir: true,
            open: false,
            depth: 0,
        },
        A11yTreeRow {
            rect: Rect::from_min_size(Pos2::new(10., 36.), Vec2::new(300., 22.)),
            path: "src/main.rs".into(),
            label: "main.rs".into(),
            is_dir: false,
            open: false,
            depth: 1,
        },
    ];
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480., 320.));
    let render = |events: Vec<egui::Event>| {
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                actions = expose_file_tree_rows(ui, tree_id, &rows, |path| path == "src/main.rs");
            },
        );
        output.textures_delta.clear();
        (
            actions,
            output
                .platform_output
                .accesskit_update
                .expect("accesskit is enabled"),
        )
    };
    let (_, update) = render(Vec::new());
    let node = |label: &str| {
        update
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some(label) || node.value() == Some(label))
            .unwrap_or_else(|| panic!("missing accessibility node {label:?}"))
    };
    let dir = node("src");
    assert_eq!(dir.role(), egui::Role::TreeItem);
    assert_eq!(dir.is_expanded(), Some(false));
    assert!(dir.supports_action(egui::accesskit::Action::Click));
    assert!(dir.supports_action(egui::accesskit::Action::Expand));
    assert!(dir.supports_action(egui::accesskit::Action::Collapse));
    let file = node("main.rs");
    assert_eq!(file.role(), egui::Role::TreeItem);
    assert_eq!(file.is_selected(), Some(true));
    assert_eq!(file.level(), Some(1));
    assert!(file.supports_action(egui::accesskit::Action::Click));
    let dir_target = tree_id.with(("a11y-file", "src")).accesskit_id();
    let file_target = tree_id.with(("a11y-file", "src/main.rs")).accesskit_id();
    let request = |action, target_node| {
        egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    let (actions, _) = render(vec![
        request(egui::accesskit::Action::Click, file_target),
        request(egui::accesskit::Action::Expand, dir_target),
    ]);
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, FileRowAction::Open(path) if path == "src/main.rs"))
    );
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, FileRowAction::SetOpen(path, true) if path == "src"))
    );
}

/// An external accessibility client closes tabs through egui_dock's close
/// button, not through `harness_pane`. The saved layout must still match
/// the dock after that action, and the tab must advertise the same stable
/// pane id the model tool reports.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accesskit_tab_close_updates_the_saved_pane_layout() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.controls.show_more = false;
    let extra = harness
        .panes
        .open_tab_at(PaneContent::Usage, None)
        .expect("open usage tab");
    let conversation = harness
        .panes
        .tab_ids()
        .into_iter()
        .find(|id| harness.panes.content_of(*id) == Some(PaneContent::Conversation))
        .expect("conversation tab");
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    let mut draw = |events: Vec<egui::Event>| {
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
    let output = draw(Vec::new());
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit is enabled");
    let expected = format!("pane id={extra} view=usage");
    // egui_dock keys tab buttons by dock area, surface/node and tab index;
    // the usage tab was appended after the conversation tab.
    let dock_tab = Id::unique("egui_dock::DockArea")
        .with((egui_dock::SurfaceIndex::main(), "surface"))
        .with((egui_dock::NodeIndex::root(), "node"))
        .with((1usize, "tab"));
    let tab_node = update
        .nodes
        .iter()
        .find(|(id, _)| *id == dock_tab.accesskit_id())
        .map(|(_, node)| node)
        .expect("usage tab has an accessibility node");
    assert_eq!(tab_node.role(), egui::Role::Tab);
    assert_eq!(tab_node.description(), Some(expected.as_str()));
    let close = dock_tab.with("close-button");
    let close_node = update
        .nodes
        .iter()
        .find(|(id, _)| *id == close.accesskit_id())
        .map(|(_, node)| node)
        .expect("usage close button has an accessibility node");
    assert_eq!(close_node.role(), egui::Role::Button);
    assert_eq!(close_node.description(), Some(expected.as_str()));
    let request = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: close.accesskit_id(),
        data: None,
    });
    draw(vec![request]);
    assert!(!harness.panes.tab_ids().contains(&extra));
    let key = harness.layout_key(harness.selected).expect("layout key");
    let layout = harness
        .book
        .layouts
        .get(&key)
        .expect("layout saved after AccessKit close");
    fn collect(node: &crate::layout::LayoutNode, out: &mut Vec<u64>) {
        match node {
            crate::layout::LayoutNode::Leaf { tabs, .. } => {
                out.extend(tabs.iter().map(|tab| tab.id));
            }
            crate::layout::LayoutNode::Split { first, second, .. } => {
                collect(first, out);
                collect(second, out);
            }
            crate::layout::LayoutNode::Unknown => {}
        }
    }
    let mut ids = Vec::new();
    if let Some(root) = &layout.root {
        collect(root, &mut ids);
    }
    assert!(ids.contains(&conversation));
    assert!(
        !ids.contains(&extra),
        "AccessKit close must update the saved layout: {ids:?}"
    );
}

/// Activating a tab through AccessKit must move focus and update the same
/// active-tab data `harness_pane focus` records.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accesskit_tab_activation_updates_the_saved_focus() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.controls.show_more = false;
    let extra = harness
        .panes
        .open_tab_at(PaneContent::Usage, None)
        .expect("open usage tab");
    let conversation = harness
        .panes
        .tab_ids()
        .into_iter()
        .find(|id| harness.panes.content_of(*id) == Some(PaneContent::Conversation))
        .expect("conversation tab");
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    fn draw(
        ctx: &egui::Context,
        harness: &mut Harness,
        art: &Art<'_>,
        bounds: Rect,
        events: Vec<egui::Event>,
    ) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, art, bounds),
        );
        output.textures_delta.clear();
    }
    draw(&ctx, &mut harness, &art, bounds, Vec::new());
    assert_eq!(harness.panes.focused_id(), Some(extra));
    let conversation_tab = Id::unique("egui_dock::DockArea")
        .with((egui_dock::SurfaceIndex::main(), "surface"))
        .with((egui_dock::NodeIndex::root(), "node"))
        .with((0usize, "tab"));
    draw(
        &ctx,
        &mut harness,
        &art,
        bounds,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: conversation_tab.accesskit_id(),
                data: None,
            },
        )],
    );
    assert_eq!(harness.panes.focused_id(), Some(conversation));
    let key = harness.layout_key(harness.selected).expect("layout key");
    let layout = harness.book.layouts.get(&key).expect("saved layout");
    let active = match layout.root.as_ref().expect("layout root") {
        crate::layout::LayoutNode::Leaf { tabs, active } => tabs
            .get(*active)
            .map(|tab| tab.id)
            .expect("active tab index"),
        other => panic!("expected one leaf, got {other:?}"),
    };
    assert_eq!(active, conversation);
}

/// AccessKit splitter `SetValue` changes the dock fraction; the saved
/// layout must record the same split that `harness_pane list` describes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accesskit_separator_set_value_updates_the_saved_layout() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.controls.show_more = false;
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    assert!(
        harness
            .panes
            .split_focused(Direction::Right, PaneContent::Usage, bounds)
    );
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    fn draw(
        ctx: &egui::Context,
        harness: &mut Harness,
        art: &Art<'_>,
        bounds: Rect,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| harness.paint_panes(ui, art, bounds),
        );
        output.textures_delta.clear();
        output
    }
    let output = draw(&ctx, &mut harness, &art, bounds, Vec::new());
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit is enabled");
    let splitter = update
        .nodes
        .iter()
        .find(|(_, node)| node.role() == egui::Role::Splitter)
        .map(|(id, _)| *id)
        .expect("split separator has an accessibility node");
    draw(
        &ctx,
        &mut harness,
        &art,
        bounds,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::SetValue,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: splitter,
                data: Some(egui::accesskit::ActionData::NumericValue(0.3)),
            },
        )],
    );
    let key = harness.layout_key(harness.selected).expect("layout key");
    let layout = harness.book.layouts.get(&key).expect("saved layout");
    match layout.root.as_ref().expect("layout root") {
        crate::layout::LayoutNode::Split { fraction, .. } => {
            assert!(
                (fraction - 0.3).abs() < 0.05,
                "AccessKit splitter value must reach Book.layouts: {fraction}"
            );
        }
        other => panic!("expected a split, got {other:?}"),
    }
}

/// Closing one of two tabs that show the same editor buffer must keep the
/// buffer for the surviving tab, exactly like `harness_pane` close.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accesskit_close_keeps_a_buffer_shown_by_another_tab() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut harness = Harness::new(&ctx);
    harness.controls.show_more = false;
    let path = PathBuf::from("a11y-shared-buffer.txt");
    harness.editor_docs.insert(
        path.clone(),
        Ok(editor::EditorDoc::new(&path, "shared".into())),
    );
    let first = harness
        .panes
        .open_tab_at(PaneContent::Editor(path.clone()), None)
        .expect("first editor tab");
    let second = harness
        .panes
        .open_tab_at(PaneContent::Editor(path.clone()), None)
        .expect("second editor tab");
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(950., 700.));
    let mut draw = |events: Vec<egui::Event>| {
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
    draw(Vec::new());
    // Conversation is tab 0; the first editor tab is tab 1.
    let dock_tab = Id::unique("egui_dock::DockArea")
        .with((egui_dock::SurfaceIndex::main(), "surface"))
        .with((egui_dock::NodeIndex::root(), "node"))
        .with((1usize, "tab"));
    draw(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: dock_tab.with("close-button").accesskit_id(),
            data: None,
        },
    )]);
    let tabs = harness.panes.tab_ids();
    assert!(!tabs.contains(&first));
    assert!(tabs.contains(&second));
    assert!(
        harness.editor_docs.contains_key(&path),
        "the surviving tab still needs the shared editor buffer"
    );
}
