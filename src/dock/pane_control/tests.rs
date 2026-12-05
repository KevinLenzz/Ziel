use super::*;
use eframe::egui::{pos2, vec2};

fn test_app(ctx: &eframe::egui::Context) -> Harness {
    let mut app = Harness::new(ctx);
    app.pane_bounds = Rect::from_min_size(pos2(0., 0.), vec2(1200., 700.));
    app
}

fn open_terminal(app: &mut Harness) -> u64 {
    app.run_pane_action(Action::Open {
        view: ViewSpec::Terminal,
        target: None,
        placement: Placement::Auto,
    })
    .expect("terminal opens");
    // The returned text includes the layout, so read the id from the dock.
    app.panes.find_view(&PaneContent::Terminal).unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn list_describes_the_conversation_and_its_protection() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let report = app.run_pane_action(Action::List).unwrap();
    assert!(report.contains("id=1"));
    assert!(report.contains("view=conversation"));
    assert!(report.contains("受保护"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn conversation_tab_cannot_be_closed_replaced_or_moved() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let terminal = open_terminal(&mut app);
    for action in [
        Action::Close { pane: Some(1) },
        Action::SetView {
            pane: Some(1),
            view: ViewSpec::Files,
        },
        Action::Move {
            pane: 1,
            target: terminal,
            direction: None,
        },
    ] {
        let error = app.run_pane_action(action).unwrap_err();
        assert!(error.contains("受保护"), "unexpected error: {error}");
    }
    assert_eq!(app.panes.content_of(1), Some(PaneContent::Conversation));
    assert_eq!(app.panes.tab_count(), 2);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn open_read_close_and_move_work_on_non_conversation_panes() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let terminal = open_terminal(&mut app);
    assert_eq!(app.panes.tab_count(), 2);
    assert_eq!(app.panes.layout().len(), 2, "auto opens a physical split");

    let read = app
        .run_pane_action(Action::Read {
            pane: Some(terminal),
            max_chars: 4000,
        })
        .unwrap();
    assert!(read.contains("terminal"));

    let files = app
        .run_pane_action(Action::Open {
            view: ViewSpec::Files,
            target: Some(terminal),
            placement: Placement::Tab,
        })
        .unwrap();
    assert!(files.contains("files"));
    assert_eq!(app.panes.tab_count(), 3);
    assert_eq!(app.panes.layout().len(), 2, "tab joins the terminal leaf");

    let files_id = app.panes.find_view(&PaneContent::Files).unwrap();
    app.run_pane_action(Action::Move {
        pane: files_id,
        target: 1,
        direction: Some(Direction::Right),
    })
    .expect("move to the conversation side");
    assert_eq!(app.panes.tab_count(), 3);

    app.run_pane_action(Action::Close {
        pane: Some(terminal),
    })
    .expect("non-conversation pane closes");
    assert_eq!(app.panes.tab_count(), 2);
    assert!(app.panes.find_view(&PaneContent::Terminal).is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn terminal_input_requires_a_terminal_and_a_live_session() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let error = app
        .run_pane_action(Action::Input {
            pane: Some(1),
            text: "ls".into(),
            submit: true,
        })
        .unwrap_err();
    assert!(error.contains("terminal"), "unexpected error: {error}");

    let terminal = open_terminal(&mut app);
    let error = app
        .run_pane_action(Action::Input {
            pane: Some(terminal),
            text: "ls".into(),
            submit: true,
        })
        .unwrap_err();
    assert!(error.contains("连接尚未建立"), "unexpected error: {error}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn files_views_open_repeatedly_and_duplicate_views_may_be_replaced() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    for _ in 0..3 {
        app.run_pane_action(Action::Open {
            view: ViewSpec::Files,
            target: None,
            placement: Placement::Auto,
        })
        .expect("each files request opens another pane");
    }
    let ids = app
        .panes
        .layout()
        .into_iter()
        .flat_map(|leaf| leaf.tabs)
        .filter(|tab| tab.content == PaneContent::Files)
        .map(|tab| tab.id)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 3, "no view-type count limit");
    assert_eq!(app.panes.tab_count(), 4);
    assert!(app.panes.find_view(&PaneContent::Conversation).is_some());

    // Replacing one tab with a view already shown elsewhere is allowed.
    let report = app
        .run_pane_action(Action::SetView {
            pane: Some(ids[0]),
            view: ViewSpec::Usage,
        })
        .unwrap();
    assert!(report.contains("usage"));
    app.run_pane_action(Action::SetView {
        pane: Some(ids[0]),
        view: ViewSpec::Files,
    })
    .expect("a second files tab may exist");
    let files = app
        .panes
        .layout()
        .into_iter()
        .flat_map(|leaf| leaf.tabs)
        .filter(|tab| tab.content == PaneContent::Files)
        .count();
    assert_eq!(files, 3);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn adapter_and_guide_views_are_readable_without_a_filesystem() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let script = AdapterScript::Web(app.book.web_providers[0].id);
    app.run_pane_action(Action::Open {
        view: ViewSpec::Adapter(script),
        target: None,
        placement: Placement::Tab,
    })
    .unwrap();
    let id = app
        .panes
        .find_view(&PaneContent::AdapterScript(script))
        .unwrap();
    let text = app
        .run_pane_action(Action::Read {
            pane: Some(id),
            max_chars: 20_000,
        })
        .unwrap();
    assert!(text.contains("fn request"), "adapter source is readable");

    app.run_pane_action(Action::Open {
        view: ViewSpec::Guide(Guide::Web),
        target: None,
        placement: Placement::Split(Direction::Right),
    })
    .unwrap();
    let id = app.panes.find_view(&PaneContent::WebGuide).unwrap();
    let text = app
        .run_pane_action(Action::Read {
            pane: Some(id),
            max_chars: 20_000,
        })
        .unwrap();
    assert!(text.contains("request(ctx)"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn model_can_list_prompt_editor_but_cannot_read_or_discard_its_draft() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let prompt = crate::prompts::Prompt::ALL[0];
    let content = PaneContent::PromptEditor(prompt);
    let id = app.panes.open_tab_at(content.clone(), None).unwrap();
    let private = "private draft text";
    app.prompt_docs.insert(
        prompt,
        crate::editor::EditorDoc::new(Path::new("prompt.txt"), private.into()),
    );
    let report = app.run_pane_action(Action::List).unwrap();
    assert!(report.contains("view=prompt-editor"));
    assert!(!report.contains(private));
    for action in [
        Action::Read {
            pane: None,
            max_chars: 4000,
        },
        Action::Read {
            pane: Some(id),
            max_chars: 4000,
        },
        Action::Close { pane: Some(id) },
        Action::SetView {
            pane: Some(id),
            view: ViewSpec::Files,
        },
    ] {
        let error = app.run_pane_action(action).unwrap_err();
        assert!(error.contains("私有设置编辑器"));
        assert!(!error.contains(private));
    }
    assert_eq!(app.panes.content_of(id), Some(content));
    assert_eq!(app.prompt_docs[&prompt].text, private);
    assert!(
        ToolArgs {
            action: "open".into(),
            view: Some("prompt-editor".into()),
            ..empty_args()
        }
        .into_action()
        .is_err()
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tool_args_parse_natural_actions_and_reject_protected_or_escaping_views() {
    let action = ToolArgs {
        action: "open".into(),
        view: Some("terminal".into()),
        placement: Some("split".into()),
        direction: Some("down".into()),
        target: Some(1),
        ..empty_args()
    }
    .into_action()
    .unwrap();
    assert_eq!(
        action,
        Action::Open {
            view: ViewSpec::Terminal,
            target: Some(1),
            placement: Placement::Split(Direction::Down),
        }
    );

    let read = ToolArgs {
        action: "read".into(),
        max_chars: Some(99_999),
        ..empty_args()
    }
    .into_action()
    .unwrap();
    assert!(matches!(
        read,
        Action::Read {
            max_chars: MAX_READ_CHARS,
            ..
        }
    ));

    let input = ToolArgs {
        action: "input".into(),
        pane: Some(3),
        text: Some("printf hi\\n".into()),
        ..empty_args()
    }
    .into_action()
    .unwrap();
    assert_eq!(
        input,
        Action::Input {
            pane: Some(3),
            text: "printf hi\\n".into(),
            submit: true,
        }
    );

    let typed = ToolArgs {
        action: "type".into(),
        text: Some("partial".into()),
        submit: Some(false),
        ..empty_args()
    }
    .into_action()
    .unwrap();
    assert!(matches!(typed, Action::Input { submit: false, .. }));

    let error = ToolArgs {
        action: "input".into(),
        ..empty_args()
    }
    .into_action()
    .unwrap_err();
    assert!(error.contains("text"));

    let error = ToolArgs {
        action: "input".into(),
        text: Some("x".repeat(MAX_INPUT_BYTES + 1)),
        ..empty_args()
    }
    .into_action()
    .unwrap_err();
    assert!(error.contains("过长"));

    let error = ToolArgs {
        action: "open".into(),
        view: Some("conversation".into()),
        ..empty_args()
    }
    .into_action()
    .unwrap_err();
    assert!(error.contains("受保护"));

    let error = ToolArgs {
        action: "open".into(),
        view: Some("editor".into()),
        path: Some("../secret".into()),
        ..empty_args()
    }
    .into_action()
    .unwrap_err();
    assert!(error.contains("相对路径"));

    let error = ToolArgs {
        action: "move".into(),
        pane: Some(2),
        ..empty_args()
    }
    .into_action()
    .unwrap_err();
    assert!(error.contains("target"));
}

fn empty_args() -> ToolArgs {
    ToolArgs {
        action: String::new(),
        pane: None,
        target: None,
        view: None,
        path: None,
        guide: None,
        adapter: None,
        adapter_id: None,
        placement: None,
        direction: None,
        max_chars: None,
        text: None,
        submit: None,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn control_bus_hands_actions_to_the_ui_thread() {
    let ctx = eframe::egui::Context::default();
    let mut app = test_app(&ctx);
    let control = app.pane_control.clone();
    let worker =
        std::thread::spawn(move || futures::executor::block_on(control.execute(Action::List)));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !app.pane_control.has_pending() {
        assert!(
            std::time::Instant::now() < deadline,
            "pane request never reached the UI"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_pane_control();
    let report = worker.join().expect("worker").expect("reply");
    assert!(report.contains("view=conversation"));
}
