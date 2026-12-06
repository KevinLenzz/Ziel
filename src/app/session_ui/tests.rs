use super::*;
use crate::{Palette, load_art};

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn web_search_plan_follows_the_toggle_model_mode_and_providers() {
    let mut providers = crate::websearch::default_web_providers();
    providers[0].api_key = "tavily-key".into();
    let plan = Harness::conversation_search(true, false, &providers)
        .expect("a configured search provider is enough")
        .expect("real models with the toggle on must get the search tool");
    assert_eq!(plan.provider.id, 1);
    assert!(
        Harness::conversation_search(false, false, &providers)
            .unwrap()
            .is_none(),
        "the toggle must gate the tool"
    );
    assert!(
        Harness::conversation_search(true, true, &providers)
            .unwrap()
            .is_none(),
        "the demo provider never performs network search"
    );
    assert!(
        Harness::conversation_search(true, false, &[])
            .expect_err("enabled search without providers must be reported")
            .contains("没有搜索提供方")
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn main_composer_can_stage_config_requests_without_sending_chat_or_toml() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let thread = app.active_thread();
    app.controls.attachments.insert(
        thread,
        vec![Attachment::text("draft.txt", 4, "text", false)],
    );
    app.draft = "/config set a second reviewer".into();
    app.send_draft(&ctx);
    assert!(app.controls.show_more);
    assert_eq!(app.controls.tab, Tab::Config);
    assert_eq!(app.controls.config.ai_request, "set a second reviewer");
    assert!(!app.controls.jobs.is_active(thread));
    assert!(app.controls.config.ai.is_none());
    assert_eq!(app.controls.attachments[&thread].len(), 1);
    assert!(app.draft.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn provider_failure_keeps_history_and_the_failed_turn_visible_and_retryable() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let parent = app.selected;
    let index = app
        .book
        .delegate(
            parent,
            "Child".into(),
            Permission::Plan,
            |_| false,
            &mut *app.store,
        )
        .unwrap();
    app.conversations.push(Conversation::default());
    app.select_session(index);
    let thread = app.active_thread();
    let old = Pair::new("Earlier question", "Earlier answer").stored();
    app.store.append(thread, &old).unwrap();
    app.ensure_history();

    let queue = app.controls.queues.entry(thread).or_default();
    assert!(queue.push("Leave this queued".into(), Vec::new()).is_ok());
    let file = Attachment::text("retry.txt", 4, "text", false);
    for (question, progress) in [
        ("Failed before output", ""),
        ("Failed during output", "Visible partial reply"),
    ] {
        app.draft.clear();
        app.controls.pending.insert(
            thread,
            Pending {
                question: question.into(),
                attachments: vec![file.name.clone()],
                files: vec![file.clone()],
                ..Default::default()
            },
        );
        let mut events = Vec::new();
        if !progress.is_empty() {
            events.push(JobEvent {
                thread,
                update: JobUpdate::Token(progress.into()),
            });
        }
        events.push(JobEvent {
            thread,
            update: JobUpdate::Finished(Err(ProviderError {
                kind: ErrorKind::Disconnected,
                message: "loopback failure".into(),
            })),
        });
        app.apply_job_events(events, &ctx);
        assert!(!app.controls.pending.contains_key(&thread));
        assert_eq!(app.draft, question);
        assert_eq!(app.controls.attachments[&thread].len(), 1);
        assert_eq!(app.controls.attachments[&thread][0].bytes, file.bytes);
        assert!(
            matches!(&app.status, Notice::Error(message) if message.contains("loopback failure"))
        );
    }
    assert_eq!(app.active_thread(), thread);
    assert!(
        app.panes
            .find_view(&crate::PaneContent::Conversation)
            .is_some()
    );
    assert!(app.controls.queues[&thread].paused);
    app.poll_sessions(&ctx);
    assert!(!app.controls.jobs.is_active(thread));
    assert_eq!(app.controls.queues[&thread].len(), 1);
    let view = &app.conversations[index];
    assert!(matches!(
        view.task_status,
        TaskStatus::Completed {
            outcome: Outcome::Failure,
            ..
        }
    ));
    assert_eq!(view.llm_connection, Some(LlmConnection::Disconnected));
    assert_eq!(app.book.sessions[parent].thread().messages().count(), 0);

    let history = app.store.page(thread, 3, 3).unwrap();
    assert_eq!(history[0], old);
    assert!(history[1..].iter().all(StoredPair::failed));
    assert!(history[1].answer.is_empty());
    assert_eq!(history[2].answer, "Visible partial reply");
    let context = app
        .book
        .context(index, &mut *app.store, "Retry", None, None, false)
        .unwrap();
    assert_eq!(
        context,
        [
            (provider::Role::User, old.question),
            (provider::Role::Assistant, old.answer),
            (provider::Role::User, "Retry".into())
        ]
    );
    // Fewer than four turns means there is no older history to summarize; the
    // failed turn is already excluded from context.
    assert!(!app.book.compact(index, &mut *app.store).unwrap());
    let compacted = app
        .book
        .context(index, &mut *app.store, "Retry", None, None, false)
        .unwrap();
    assert!(
        compacted
            .iter()
            .all(|(_, text)| !text.contains("Failed") && !text.contains("Visible partial reply"))
    );

    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let size = egui::vec2(1100., 900.);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| app.chat(ui, &art, crate::WindowLayout::new(size, 0., 0.)),
    );
    output.textures_delta.clear();
    let painted = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text.galley.text())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    for text in [
        "Earlier answer",
        "Failed before output",
        "Visible partial reply",
        i18n::t(app.book.language, Key::ReplyFailed),
    ] {
        assert!(painted.contains(text), "missing {text:?} from {painted:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regeneration_promotes_only_the_latest_turn_and_never_rewrites_prefix_turns() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let index = app.selected;
    let thread = app.active_thread();
    // Start from an empty transcript; Harness::new seeds one demo pair.
    app.store.remove(thread).unwrap();
    for (question, answer) in [("q0", "a0"), ("q1", "a1"), ("q2", "a2")] {
        app.store
            .append(thread, &Pair::new(question, answer).stored())
            .unwrap();
    }
    let pending = |position: usize, question: &str, answer: &str| {
        let mut pending = Pending {
            question: question.into(),
            regenerates: Some(position),
            ..Pending::default()
        };
        pending.progress = answer.into();
        pending
    };

    // A historical retry keeps the adopted answer so later turns keep the
    // same prefix they were generated against.
    let mut view = Conversation::default();
    view.load_latest(0, app.store.page(thread, 3, 3).unwrap());
    let (result, promote) = finish_regeneration(
        &mut *app.store,
        &mut view,
        thread,
        1,
        pending(1, "q1", "fresh historical"),
        Ok("fresh historical".into()),
        crate::i18n::Lang::Zh,
    );
    assert!(result.is_ok());
    assert!(!promote);
    assert_eq!(view.pairs[1].answer, "a1");
    let saved = app.store.page(thread, 2, 1).unwrap().pop().unwrap();
    assert_eq!(saved.answer, "a1");
    assert_eq!(saved.alternatives.len(), 1);
    assert_eq!(saved.alternatives[0].answer, "fresh historical");

    // Regenerating the last turn makes the new reply current and retains
    // the old one as a read-only alternative.
    let mut view = Conversation::default();
    view.load_latest(0, app.store.page(thread, 3, 3).unwrap());
    let (result, promote) = finish_regeneration(
        &mut *app.store,
        &mut view,
        thread,
        2,
        pending(2, "q2", "fresh latest"),
        Ok("fresh latest".into()),
        crate::i18n::Lang::Zh,
    );
    assert!(result.is_ok());
    assert!(promote);
    assert_eq!(view.pairs[2].answer, "fresh latest");
    assert_eq!(view.pairs[2].stored().alternatives[0].answer, "a2");
    let saved = app.store.page(thread, 3, 1).unwrap().pop().unwrap();
    assert_eq!(saved.answer, "fresh latest");
    assert_eq!(saved.alternatives.len(), 1);
    assert_eq!(saved.alternatives[0].answer, "a2");

    // A changed target is refused instead of overwriting another turn.
    let (result, promote) = finish_regeneration(
        &mut *app.store,
        &mut Conversation::default(),
        thread,
        0,
        pending(0, "q1", "wrong target"),
        Ok("wrong target".into()),
        crate::i18n::Lang::Zh,
    );
    assert!(result.is_err());
    assert!(!promote);
    assert_eq!(app.store.page(thread, 1, 1).unwrap()[0].answer, "a0");
    assert!(app.conversations[index].pairs.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regeneration_requires_a_real_model_without_attachments_or_a_busy_queue() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let index = app.selected;
    let thread = app.active_thread();
    app.store.remove(thread).unwrap();
    app.store
        .append(thread, &Pair::new("q", "a").stored())
        .unwrap();
    app.ensure_history();
    assert_eq!(app.conversations[index].pairs.len(), 1);
    let demo = app.regenerate(index, 0, &ctx).unwrap_err();
    assert_eq!(demo, i18n::t(app.book.language, Key::RegenerateRealModel));

    app.book.sessions[index].config.model =
        crate::provider::ModelKey::new("https://x.test/v1", "m");
    app.conversations[index].pairs[0].attachments = vec!["note.txt".into()];
    let files = app.regenerate(index, 0, &ctx).unwrap_err();
    assert_eq!(
        files,
        i18n::t(app.book.language, Key::RegenerateMissingAttachments)
    );

    app.conversations[index].pairs[0].attachments.clear();
    app.controls
        .queues
        .entry(thread)
        .or_default()
        .push("queued".into(), Vec::new())
        .ok()
        .unwrap();
    let busy = app.regenerate(index, 0, &ctx).unwrap_err();
    assert_eq!(busy, i18n::t(app.book.language, Key::RegenerateBusy));
    assert!(!app.controls.jobs.is_active(thread));
    assert!(app.controls.pending.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn paging_and_background_reply_stay_on_their_original_branches() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let original = app.active_thread();
    for n in 0..(PAGE_SIZE * 2 + 3) {
        app.store
            .append(
                original,
                &StoredPair {
                    question: format!("Question {n}"),
                    alternatives: Vec::new(),
                    answer: "Answer".into(),
                    reasoning: None,
                    bookmarked: false,
                    hidden: false,
                    attachments: Vec::new(),
                    created_at: None,
                    sources: Vec::new(),
                    notices: Vec::new(),
                },
            )
            .unwrap();
    }
    app.ensure_history();
    assert_eq!(app.conversations[3].pairs.len(), PAGE_SIZE);
    assert!(app.conversations[3].first > 0);
    assert!(app.book.compact(3, &mut *app.store).unwrap());
    for _ in 0..3 {
        app.load_earlier(3);
    }
    assert_eq!(app.conversations[3].first, 0);
    assert_eq!(app.conversations[3].pairs[0].question, QUESTION);
    app.draft = "只属于原分支的回复".into();
    app.send_draft(&ctx);
    app.poll_sessions(&ctx);
    assert_eq!(app.conversations[3].task_status, TaskStatus::Working);
    app.book.fork(3, "fork".into(), &mut *app.store).unwrap();
    app.switch_view(original);
    let fork = app.active_thread();
    for _ in 0..4 {
        app.poll_sessions(&ctx);
    }
    let original_end = app.store.len(original).unwrap();
    assert_eq!(original_end, app.store.len(fork).unwrap() + 1);
    assert_eq!(
        app.store.page(original, original_end, 1).unwrap()[0].question,
        "只属于原分支的回复"
    );
    assert_eq!(
        app.controls.parked[&original].task_status,
        TaskStatus::Completed {
            outcome: Outcome::Success,
            seen: false
        }
    );
    assert_eq!(app.conversations[3].task_status, TaskStatus::Idle);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sidebar_creation_buttons_keep_their_own_scope() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.add_workspace("Project A", "").unwrap();
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds =
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(crate::SIDEBAR_WIDTH, 780.));
    let render = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                app.sidebar(ui, &art);
                app.session_dialog(ui, &art);
            },
        );
        out.textures_delta.clear();
        out
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        render(app, vec![press(false)]);
    };
    let find_text = |out: &egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let output = render(&mut app, vec![]);
    let plus = |out: &egui::FullOutput, title: &str| {
        let title = find_text(out, title);
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id() => {
                    let rect = mesh.calc_bounds();
                    (rect.y_range().contains(title.center().y) && rect.left() > title.right())
                        .then(|| rect.center())
                }
                _ => None,
            })
            .expect("each title has its own adjacent plus")
    };
    assert_eq!(output.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id())).count(), 6);
    click(&mut app, plus(&output, "Workspace"));
    assert!(matches!(
        app.controls.dialog,
        Some(Dialog::NewWorkspace { .. })
    ));
    assert!(app.workspace_open);
    assert_eq!(app.book.workspaces.len(), 3);
    app.controls.dialog = None;
    render(&mut app, vec![]);
    click(&mut app, plus(&output, "Project A"));
    assert!(matches!(
        app.controls.dialog,
        Some(Dialog::NewSession { workspace: 2, .. })
    ));
    assert!(!app.controls.collapsed_workspaces.contains(&2));
    app.controls.dialog = None;
    // The second plus after a named workspace creates a structural node.
    let project = find_text(&output, "Project A");
    let mut workspace_pluses = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == textures["plus-circle"].id() => {
                let rect = mesh.calc_bounds();
                (rect.y_range().contains(project.center().y) && rect.left() > project.right())
                    .then(|| rect.center())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    workspace_pluses.sort_by(|left, right| left.x.total_cmp(&right.x));
    assert_eq!(
        workspace_pluses.len(),
        2,
        "session and node creation are separate"
    );
    click(&mut app, workspace_pluses[1]);
    assert!(matches!(app.controls.dialog, Some(Dialog::NewNode(_))));
    app.controls.dialog = None;
    // A direct workspace session has no Git worktree choice.
    click(&mut app, workspace_pluses[0]);
    let direct = render(&mut app, vec![]);
    assert!(!direct.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("worktree"))));
    app.controls.dialog = None;
    app.choose_chat(CHAT_NAMES.len(), false);
    render(&mut app, vec![]);
    click(&mut app, plus(&output, "Chat"));
    assert!(matches!(
        app.controls.dialog,
        Some(Dialog::NewSession {
            workspace: CHAT_CONTAINER,
            ..
        })
    ));
    assert!(app.chats_open);
    let out = render(&mut app, vec![]);
    assert!(!out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().contains("worktree"))));
    render(&mut app, vec![]);
    click(&mut app, find_text(&out, "创建 Chat 会话").center());
    assert_eq!(app.book.sessions[app.selected].workspace, CHAT_CONTAINER);
    let mut composer = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let height = ui.available_height();
            app.composer(ui, &art, height)
        },
    );
    composer.textures_delta.clear();
    assert!(!composer.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == textures["git-merge"].id())));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn more_theme_cards_clip_to_the_content_margin() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| app.more_screen(ui, &art, bounds),
    );
    output.textures_delta.clear();
    let body_right = bounds.right() - 14.;
    let card_clip = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Mocha" => {
                Some(shape.clip_rect.right())
            }
            _ => None,
        })
        .expect("the horizontally scrolled Mocha card is painted");
    assert!(
        card_clip <= body_right + 0.5,
        "theme cards must clip at the content margin, not the window edge: {card_clip} > {body_right}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn desktop_tab_warns_and_matches_the_platform() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    app.controls.tab = Tab::Desktop;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| app.more_screen(ui, &art, bounds),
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
    let lang = app.book.language;
    let has = |needle: &str| texts.iter().any(|text| text.contains(needle));
    assert!(has(i18n::t(lang, Key::DesktopTitle)));
    // The privacy warning is the core consent signal; it must be visible.
    assert!(has(i18n::t(lang, Key::DesktopWarning)));
    #[cfg(not(target_arch = "wasm32"))]
    assert!(
        has(i18n::t(lang, Key::DesktopEnable)),
        "the native settings page must offer the opt-in toggle"
    );
    #[cfg(target_arch = "wasm32")]
    assert!(
        has(i18n::t(lang, Key::DesktopUnavailable)),
        "the browser must state that the desktop tool is unavailable"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn roomy_surfaces_use_app_type_not_egui_defaults() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 500.));
    let size_of = |out: &egui::FullOutput, text: &str| -> f32 {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    t.galley.job.sections.first().map(|s| s.format.font_id.size)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {text}"))
    };
    let run = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                if app.controls.show_more {
                    app.more_screen(ui, &art, bounds);
                }
                app.session_dialog(ui, &art);
            },
        );
        out.textures_delta.clear();
        out
    };
    app.controls.show_more = true;
    let more = run(&mut app, vec![]);
    assert_eq!(size_of(&more, "更多"), 21.);
    assert_eq!(size_of(&more, "记忆"), 16.);
    app.controls.show_more = false;
    app.controls.dialog = Some(Dialog::NewSession {
        workspace: CHAT_CONTAINER,
        node: None,
        title: String::new(),
    });
    run(&mut app, vec![]);
    let dialog = run(&mut app, vec![]);
    assert_eq!(size_of(&dialog, "创建会话"), 21.);
    assert_eq!(size_of(&dialog, "创建 Chat 会话"), 16.);
    app.controls.dialog = None;

    // Popup lists (and their submenus) inherit the roomy menu style.
    let menu_ctx = egui::Context::default();
    crate::theme::apply_ui_font_size(&menu_ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
    let trigger = std::cell::Cell::new(egui::Rect::NOTHING);
    let menu_style = std::cell::RefCell::new(None);
    let menu = |events| {
        let mut out = menu_ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.button("More");
                trigger.set(response.rect);
                show_menu(&response, 1., |ui| {
                    *menu_style.borrow_mut() = Some(ui.style().clone());
                    let _ = ui.button("恢复已归档对话");
                });
            },
        );
        out.textures_delta.clear();
        out
    };
    menu(vec![]);
    let pos = trigger.get().center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    menu(vec![egui::Event::PointerMoved(pos), press(true)]);
    menu(vec![press(false)]);
    let style = menu_style.borrow().clone().expect("menu did not open");
    assert_eq!(style.text_styles[&egui::TextStyle::Button].size, 16.);
    assert_eq!(style.text_styles[&egui::TextStyle::Body].size, 16.);
    assert_eq!(style.spacing.item_spacing.y, 4.);
    assert_eq!(style.spacing.button_padding, egui::vec2(10., 6.));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sidebar_toggle_uses_configured_light_and_dark_themes() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    app.book.theme = crate::theme::ThemeKind::DefaultLight;
    app.theme_kind = crate::theme::ThemeKind::DefaultLight;
    app.book.light_theme = crate::theme::ThemeKind::Latte;
    app.book.dark_theme = crate::theme::ThemeKind::Mocha;
    app.toggle_light_dark(&ctx, &art);
    assert_eq!(app.theme_kind, crate::theme::ThemeKind::Mocha);
    assert_eq!(app.book.theme, crate::theme::ThemeKind::Mocha);
    app.toggle_light_dark(&ctx, &art);
    assert_eq!(app.theme_kind, crate::theme::ThemeKind::Latte);
    assert_eq!(app.book.theme, crate::theme::ThemeKind::Latte);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn code_tab_edits_the_code_theme_without_touching_the_app_theme() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    app.controls.tab = Tab::Code;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 1500.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        out.textures_delta.clear();
        out
    };
    let output = frame(&mut app, vec![]);
    let text = |needle: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == needle => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
    };
    for label in ["代码块主题", "Paper", "Ink", "关键字", "代码块"] {
        assert!(text(label).is_some(), "missing code tab label {label:?}");
    }
    assert_eq!(app.book.code_theme.kind, crate::theme::CodeThemeKind::Paper);
    let ink = text("Ink").expect("Ink preset");
    let press = |pressed| egui::Event::PointerButton {
        pos: ink,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(ink), press(true)]);
    frame(&mut app, vec![press(false)]);
    assert_eq!(app.book.code_theme.kind, crate::theme::CodeThemeKind::Ink);
    assert_eq!(app.book.theme, crate::theme::ThemeKind::DefaultLight);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn transcript_append_keeps_existing_text_separate() {
    let mut draft = String::new();
    push_transcript(&mut draft, "你好");
    assert_eq!(draft, "你好");
    push_transcript(&mut draft, "世界");
    assert_eq!(draft, "你好 世界");
    let mut spaced = "已经有空格 ".to_owned();
    push_transcript(&mut spaced, "继续");
    assert_eq!(spaced, "已经有空格 继续");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn voice_tab_lists_providers_and_opens_voice_views() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    app.controls.tab = Tab::Voice;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720., 1600.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        out.textures_delta.clear();
        out
    };
    let find = |out: &egui::FullOutput, needle: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {needle}"))
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };

    let output = frame(&mut app, vec![]);
    for label in [
        "语音输入提供方",
        "OpenAI Whisper",
        "Deepgram Listen",
        "识别语言",
        "添加语音提供方",
    ] {
        assert!(
            output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label)),
            "missing voice tab label {label:?}"
        );
    }
    click(&mut app, find(&output, "语音适配器编写规则"));
    assert_eq!(app.pending_view, Some(crate::PaneContent::VoiceGuide));
    assert!(!app.controls.show_more);

    app.controls.show_more = true;
    app.controls.tab = Tab::Voice;
    let output = frame(&mut app, vec![]);
    click(&mut app, find(&output, "编辑 Rhai 适配脚本"));
    assert_eq!(
        app.pending_view,
        Some(crate::PaneContent::AdapterScript(AdapterScript::Voice(1)))
    );
    assert!(!app.controls.show_more);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_adapter_tab_opens_its_shared_editor_and_guide() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.book
        .doc_providers
        .push(crate::documents::DocProvider::new(1));
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720., 1600.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        out.textures_delta.clear();
        out
    };
    let find = |out: &egui::FullOutput, needle: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {needle}"))
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };

    let web_id = app.book.web_providers[0].id;
    let image_id = app.book.image_providers[0].id;
    for (tab, guide, script) in [
        (
            Tab::Web,
            crate::PaneContent::WebGuide,
            AdapterScript::Web(web_id),
        ),
        (
            Tab::Voice,
            crate::PaneContent::VoiceGuide,
            AdapterScript::Voice(1),
        ),
        (
            Tab::Images,
            crate::PaneContent::ImageGuide,
            AdapterScript::Image(image_id),
        ),
        (
            Tab::Docs,
            crate::PaneContent::DocGuide,
            AdapterScript::Document(1),
        ),
    ] {
        app.controls.show_more = true;
        app.controls.tab = tab;
        app.pending_view = None;
        let output = frame(&mut app, vec![]);
        for label in ["编辑 Rhai 适配脚本", "适配器文档", "删除"] {
            assert!(
                output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == label)),
                "{tab:?} is missing adapter action {label:?}"
            );
        }
        click(&mut app, find(&output, "适配器文档"));
        assert_eq!(app.pending_view, Some(guide), "{tab:?} docs button");
        assert!(!app.controls.show_more);
        app.controls.show_more = true;
        let output = frame(&mut app, vec![]);
        click(&mut app, find(&output, "编辑 Rhai 适配脚本"));
        let content = crate::PaneContent::AdapterScript(script);
        assert_eq!(
            app.pending_view.as_ref(),
            Some(&content),
            "{tab:?} script button"
        );
        assert!(!app.controls.show_more);
        // The main dock processes the queued request on the first frame
        // back from More and draws the new editor on the following frame.
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| app.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
        }
        assert_eq!(
            app.panes
                .focused_id()
                .and_then(|id| app.panes.content_of(id)),
            Some(content)
        );
        assert!(app.script_docs.contains_key(&script));
        app.discard_adapter_script(script);
    }

    app.controls.show_more = true;
    app.controls.tab = Tab::Images;
    let count = app.book.image_providers.len();
    let output = frame(&mut app, vec![]);
    click(&mut app, find(&output, i18n::t(Lang::Zh, Key::AddProvider)));
    assert_eq!(app.book.image_providers.len(), count + 1);
    let output = frame(&mut app, vec![]);
    click(&mut app, find(&output, "删除"));
    assert_eq!(app.book.image_providers.len(), count);
    assert!(
        !app.book
            .image_providers
            .iter()
            .any(|provider| provider.id == image_id)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pending_notices_are_persisted_and_reloaded_with_the_answer() {
    use crate::attachment_flow::{NoticeKind, ReplyNotice};

    let notice = ReplyNotice {
        kind: NoticeKind::ImageFallback,
        subject: "shot.png".into(),
        detail: "OpenAI-compatible Vision".into(),
    };
    let pending = Pending {
        question: "What is this?".into(),
        regenerates: None,
        attachments: vec!["shot.png".into()],
        files: Vec::new(),
        sources: Vec::new(),
        notices: vec![notice.clone()],
        progress: "partial".into(),
        reasoning: None,
    };
    let stored = pending.stored("answer".into());
    assert_eq!(stored.notices.as_slice(), std::slice::from_ref(&notice));
    assert_eq!(stored.attachments, ["shot.png"]);
    let pair = crate::conversation::Pair::from(stored);
    assert_eq!(pair.notices, [notice]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn more_navigates_and_create_can_be_cancelled_or_skip_worktree() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 500.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                if app.controls.show_more {
                    app.more_screen(ui, &art, bounds);
                } else {
                    app.profile_controls(ui, &art);
                }
                app.session_dialog(ui, &art);
            },
        );
        out.textures_delta.clear();
        out
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };
    let icon = |out: egui::FullOutput, name: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == textures[name].id() => {
                    Some(mesh.calc_bounds().center())
                }
                _ => None,
            })
            .expect("navigation icon is painted")
    };
    let more = icon(frame(&mut app, vec![]), "more-horizontal");
    let selected = app.active_thread();
    click(&mut app, more);
    assert!(app.controls.show_more);
    assert!(!egui::Popup::is_any_open(&ctx));
    let back = icon(frame(&mut app, vec![]), "arrow-left");
    click(&mut app, back);
    assert!(!app.controls.show_more);
    assert_eq!(app.active_thread(), selected);

    let text = |out: egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("creation dialog is painted")
    };
    let text_last = |out: egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .next_back()
            .expect("dialog button is painted")
    };
    let before = app.book.sessions.len();
    app.open_new_session(1);
    frame(&mut app, vec![]);
    let cancel = text(frame(&mut app, vec![]), "取消");
    click(&mut app, cancel);
    assert!(app.controls.dialog.is_none());
    assert_eq!(app.book.sessions.len(), before);
    // Only a Repo Node offers a worktree; a direct workspace session does not.
    app.open_new_session(1);
    frame(&mut app, vec![]);
    let create = text_last(frame(&mut app, vec![]), "创建会话");
    click(&mut app, create);
    assert_eq!(app.book.sessions.len(), before + 1);
    assert_eq!(app.book.sessions[app.selected].workspace, 1);
    assert_eq!(app.book.sessions[app.selected].node, None);
    assert!(app.book.sessions[app.selected].worktree.is_none());
    assert_eq!(
        app.book.sessions[app.selected].config,
        app.book.default_config
    );

    let node = app
        .book
        .add_node(1, "Repo Node", "repo", "内置提示词", true)
        .unwrap();
    let before = app.book.sessions.len();
    app.open_new_session_in_node(1, node);
    frame(&mut app, vec![]);
    let skip = text(frame(&mut app, vec![]), "不创建 worktree");
    click(&mut app, skip);
    assert_eq!(app.book.sessions.len(), before + 1);
    assert_eq!(app.book.sessions[app.selected].workspace, 1);
    assert_eq!(app.book.sessions[app.selected].node, Some(node));
    assert!(app.book.sessions[app.selected].worktree.is_none());
}

/// The More archive tab lists archived workspaces and sessions and can
/// restore everything without touching any transcripts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn archive_tab_restores_workspaces_and_sessions() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    app.controls.tab = Tab::Archive;
    app.book.workspaces[1].archived = true;
    app.book.sessions[0].archived = true;
    let node = app
        .book
        .add_node(1, "Core", "crates/core", "node prompt", false)
        .unwrap();
    app.book.archive_node(node);
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 1200.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        out.textures_delta.clear();
        out
    };
    frame(&mut app, vec![]);
    let output = frame(&mut app, vec![]);
    let painted: String = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        painted.contains(i18n::t(app.book.language, Key::ArchiveNodes)),
        "archived nodes are listed in More: {painted}"
    );
    let label = i18n::t(app.book.language, Key::ArchiveRestoreAll);
    let row = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("restore-all button is painted");
    let pos = row.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
    frame(&mut app, vec![press(false)]);
    assert!(!app.book.workspaces[1].archived);
    assert!(!app.book.sessions[0].archived);
    assert!(!app.book.archived_nodes.contains(&node));
}

/// The archive tab can permanently delete a session after an explicit
/// The transcript is removed from the store, not hidden.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn archive_tab_permanently_deletes_a_session() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let removed_thread = app.book.sessions[0].thread().id;
    app.book.sessions[0].archived = true;
    app.selected = 0;
    app.selected_chats = vec![0];
    app.controls.show_more = true;
    app.controls.tab = Tab::Archive;
    let before = app.book.sessions.len();
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                app.more_screen(ui, &art, bounds);
                app.session_dialog(ui, &art);
            },
        );
        out.textures_delta.clear();
        out
    };
    let text_pos = |out: egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("button {label:?} is painted"))
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };

    let delete = text_pos(
        frame(&mut app, vec![]),
        i18n::t(app.book.language, Key::ArchiveDelete),
    );
    click(&mut app, delete);
    assert!(matches!(
        app.controls.dialog,
        Some(Dialog::DeleteArchived {
            target: ArchiveDeleteTarget::Session(0)
        })
    ));
    let confirm = text_pos(
        frame(&mut app, vec![]),
        i18n::t(app.book.language, Key::ArchiveDeleteConfirm),
    );
    click(&mut app, confirm);
    assert!(app.controls.dialog.is_none());
    assert_eq!(app.book.sessions.len(), before - 1);
    assert_eq!(app.conversations.len(), app.book.sessions.len());
    assert_eq!(app.store.len(removed_thread).unwrap(), 0);
    assert!(
        app.book.sessions.get(app.selected).is_some(),
        "selection must be remapped after deletion"
    );
    assert!(
        !app.book.sessions.iter().any(|session| session
            .threads
            .iter()
            .any(|thread| thread.id == removed_thread)),
        "the deleted thread is gone from the book"
    );
}

/// Archived nodes are listed in More and can be permanently deleted with
/// their sessions; the transcript is removed from the store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn archive_tab_restores_and_permanently_deletes_a_node() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let node = app
        .book
        .add_node(1, "Core", "crates/core", "node prompt", false)
        .unwrap();
    let id = app.book.reserve(&mut *app.store).unwrap();
    let thread = id;
    app.book
        .create(1, Some(node), "Node session".into(), id, None);
    app.conversations.push(Conversation::default());
    let before = app.book.sessions.len();
    app.book.archive_node(node);
    app.controls.show_more = true;
    app.controls.tab = Tab::Archive;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                app.more_screen(ui, &art, bounds);
                app.session_dialog(ui, &art);
            },
        );
        out.textures_delta.clear();
        out
    };
    let text_pos = |out: egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("button {label:?} is painted"))
    };
    let click = |app: &mut Harness, pos| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };
    let output = frame(&mut app, vec![]);
    let painted: String = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        painted.contains(i18n::t(app.book.language, Key::ArchiveNodes)),
        "nodes have their own archive section: {painted}"
    );
    assert!(
        painted.contains("Core"),
        "the archived node is listed: {painted}"
    );

    // Restore first, then archive again and permanently delete.
    let restore = text_pos(
        frame(&mut app, vec![]),
        i18n::t(app.book.language, Key::ArchiveRestore),
    );
    click(&mut app, restore);
    assert!(!app.book.is_node_archived(node));
    assert!(app.book.is_visible(app.book.sessions.len() - 1));
    app.book.archive_node(node);
    let delete = text_pos(
        frame(&mut app, vec![]),
        i18n::t(app.book.language, Key::ArchiveDelete),
    );
    click(&mut app, delete);
    assert!(matches!(
        app.controls.dialog,
        Some(Dialog::DeleteArchived {
            target: ArchiveDeleteTarget::Node {
                workspace: 1,
                node: target
            }
        }) if target == node
    ));
    let confirm = text_pos(
        frame(&mut app, vec![]),
        i18n::t(app.book.language, Key::ArchiveDeleteConfirm),
    );
    click(&mut app, confirm);
    assert!(app.controls.dialog.is_none());
    assert!(!app.book.archived_nodes.contains(&node));
    assert!(app.book.node(1, Some(node)).is_none());
    assert_eq!(app.book.sessions.len(), before - 1);
    assert_eq!(app.conversations.len(), app.book.sessions.len());
    assert_eq!(app.store.len(thread).unwrap(), 0);
    assert!(app.controls.tab == Tab::Archive && app.controls.show_more);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn font_size_row_text_centers_align() {
    let ctx = egui::Context::default();
    crate::theme::apply_ui_font_size(&ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800., 300.),
            )),
            ..Default::default()
        },
        |ui| {
            crate::roomy_style(ui.style_mut(), 1.);
            labeled_row(ui, button_row_height(ui), |ui| {
                ui.label(i18n::t(Lang::Zh, Key::FontSize));
                for (key, _) in [
                    (Key::FontSizeSmall, 14.),
                    (Key::FontSizeStandard, 16.),
                    (Key::FontSizeLarge, 18.),
                    (Key::FontSizeExtraLarge, 20.),
                ] {
                    let _ = ui.selectable_label(false, i18n::t(Lang::Zh, key));
                }
            });
        },
    );
    out.textures_delta.clear();
    let centers: Vec<(String, f32)> = out
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_owned(),
                text.visual_bounding_rect().center().y,
            )),
            _ => None,
        })
        .collect();
    let label = centers
        .iter()
        .find(|(text, _)| text == i18n::t(Lang::Zh, Key::FontSize))
        .map(|(_, y)| *y)
        .expect("font size label");
    for (key, _) in [(Key::FontSizeSmall, ()), (Key::FontSizeStandard, ())] {
        let text = i18n::t(Lang::Zh, key);
        let y = centers
            .iter()
            .find(|(center, _)| center == text)
            .map(|(_, y)| *y)
            .expect("font size option");
        assert!(
            (label - y).abs() < 0.5,
            "font-size row centers must align: {label} vs {y} for {text}"
        );
    }
}

/// The More view exposes the UI font presets; choosing one must update the
/// persisted book and the app-wide text styles, not just this screen.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn font_presets_change_the_global_style_and_persist() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    app.controls.show_more = true;
    let textures = load_art(&ctx, false);
    let art = Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: Palette::new(false),
        textures: &textures,
    };
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.more_screen(ui, &art, bounds),
        );
        out.textures_delta.clear();
        out
    };
    frame(&mut app, vec![]);
    let label = i18n::t(app.book.language, Key::FontSizeExtraLarge);
    let row = frame(&mut app, vec![])
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("font preset is painted");
    let pos = row.center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
    frame(&mut app, vec![press(false)]);
    assert_eq!(app.book.font_size, crate::theme::MAX_UI_FONT_SIZE);
    assert_eq!(
        ctx.global_style().text_styles[&egui::TextStyle::Body].size,
        crate::theme::MAX_UI_FONT_SIZE
    );
    assert_eq!(
        ctx.global_style().text_styles[&egui::TextStyle::Heading].size,
        21. * 1.25
    );
}

fn test_art<'a>(
    textures: &'a std::collections::HashMap<&'static str, egui::TextureHandle>,
) -> Art<'a> {
    Art {
        origin: egui::Pos2::ZERO,
        scale: 1.,
        font_scale: 1.,
        colors: crate::theme::Palette::new(false),
        textures,
    }
}

fn painted_text(out: &egui::FullOutput) -> String {
    out.shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn find_label(out: &egui::FullOutput, label: &str) -> Vec<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn new_node_dialog_requires_fields_and_templates_fill_only_the_prompt() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = test_art(&textures);
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 1300.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.session_dialog(ui, &art),
        );
        out.textures_delta.clear();
        out
    };
    let click = |app: &mut Harness, pos: egui::Pos2| {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), press(true)]);
        frame(app, vec![press(false)]);
    };

    // egui animates modals in; positions move during the first frames, so
    // settle the layout before clicking any label.
    let settle = |app: &mut Harness| {
        for _ in 0..24 {
            frame(app, vec![]);
        }
    };
    app.open_new_node(1);
    settle(&mut app);
    let out = frame(&mut app, vec![]);
    let repo = find_label(&out, "Repo Node");
    assert_eq!(repo.len(), 1, "built-in template is offered");
    click(&mut app, repo[0].center());
    settle(&mut app);
    let draft = match &mut app.controls.dialog {
        Some(Dialog::NewNode(draft)) => draft,
        _ => panic!("node dialog stays open"),
    };
    assert!(draft.prompt.contains("Git 仓库节点"));
    assert!(draft.repo, "the Repo Node template suggests a repo node");
    assert!(draft.title.is_empty() && draft.folder.is_empty());

    let out = frame(&mut app, vec![]);
    let create = find_label(&out, "创建节点");
    assert_eq!(create.len(), 1);
    click(&mut app, create[0].center());
    settle(&mut app);
    let draft = match &mut app.controls.dialog {
        Some(Dialog::NewNode(draft)) => draft,
        _ => panic!("required fields keep the dialog open"),
    };
    assert_eq!(draft.error.as_deref(), Some("请填写节点名"));
    draft.title = "Core".into();
    draft.folder = "crates/core".into();
    settle(&mut app);
    let out = frame(&mut app, vec![]);
    let create = find_label(&out, "创建节点");
    click(&mut app, create[0].center());
    settle(&mut app);
    assert!(app.controls.dialog.is_none());
    let node = &app.book.workspaces[1].nodes[0];
    assert_eq!(node.title, "Core");
    assert_eq!(node.folder, "crates/core");
    assert!(node.repo);
    assert!(node.prompt.contains("Git 仓库节点"));

    // Template CRUD lives in the same dialog and is persisted with the book.
    app.open_new_node(1);
    if let Some(Dialog::NewNode(draft)) = &mut app.controls.dialog {
        draft.template_name = "Review".into();
        draft.template_prompt = "audit changes".into();
    }
    settle(&mut app);
    let out = frame(&mut app, vec![]);
    let adds = find_label(&out, "新增模板");
    assert_eq!(adds.len(), 1, "the add-template button is visible");
    click(&mut app, adds[0].center());
    settle(&mut app);
    assert_eq!(app.book.node_templates.len(), 1);
    assert_eq!(app.book.node_templates[0].name, "Review");
    settle(&mut app);
    let out = frame(&mut app, vec![]);
    let remove = find_label(&out, "删除模板");
    assert_eq!(remove.len(), 1);
    click(&mut app, remove[0].center());
    assert!(app.book.node_templates.is_empty());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn node_rows_group_sessions_and_collapse_independently() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = test_art(&textures);
    let node = app
        .book
        .add_node(1, "Core", "crates/core", "node prompt", true)
        .unwrap();
    let id = app.book.reserve(&mut *app.store).unwrap();
    app.book
        .create(1, Some(node), "Node session".into(), id, None);
    app.conversations.push(Conversation::default());
    let id = app.book.reserve(&mut *app.store).unwrap();
    app.book.create(1, None, "Direct session".into(), id, None);
    app.conversations.push(Conversation::default());
    let bounds =
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(crate::SIDEBAR_WIDTH, 900.));
    let frame = |app: &mut Harness, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| app.sidebar(ui, &art),
        );
        out.textures_delta.clear();
        out
    };
    let out = frame(&mut app, vec![]);
    let text = painted_text(&out);
    assert!(text.contains("Core · crates/core"), "{text}");
    assert!(text.contains("Node session"), "{text}");
    assert!(text.contains("Direct session"), "{text}");
    let node_title = find_label(&out, "Core · crates/core");
    let pos = node_title[0].center();
    let press = |pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos), press(true)]);
    frame(&mut app, vec![press(false)]);
    assert!(app.controls.collapsed_nodes.contains(&node));
    let text = painted_text(&frame(&mut app, vec![]));
    assert!(!text.contains("Node session"), "{text}");
    assert!(text.contains("Direct session"), "{text}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn repo_nodes_alone_expose_diff_branch_and_merge() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = test_art(&textures);
    let repo = app.book.add_node(1, "Repo", "repo", "p", true).unwrap();
    let plain = app.book.add_node(1, "Plain", "plain", "p", false).unwrap();
    let mut session = |workspace, node, title: &str| {
        let id = app.book.reserve(&mut *app.store).unwrap();
        let index = app.book.create(workspace, node, title.into(), id, None);
        app.conversations.push(Conversation::default());
        index
    };
    let repo_session = session(1, Some(repo), "repo session");
    let plain_session = session(1, Some(plain), "plain session");
    let direct_session = session(1, None, "direct session");
    let chat_session = session(CHAT_CONTAINER, None, "chat session");

    for (index, is_repo) in [
        (repo_session, true),
        (plain_session, false),
        (direct_session, false),
        (chat_session, false),
    ] {
        app.selected = index;
        app.pending_view = None;
        app.request_view(crate::panes::PaneContent::Diff);
        assert_eq!(app.pending_view.is_some(), is_repo);
        if !is_repo {
            assert!(
                matches!(&app.status, Notice::Text(text) if text.contains("Diff 视图仅用于 Git 仓库节点"))
            );
        }

        app.open_pick_view(crate::panes::Direction::Right);
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.));
        let render_picker = |app: &mut Harness| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| app.session_dialog(ui, &art),
            );
            out.textures_delta.clear();
            out
        };
        render_picker(&mut app);
        let picker = painted_text(&render_picker(&mut app));
        assert_eq!(picker.contains("Diff 视图"), is_repo, "{picker}");
        app.controls.dialog = None;

        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 2400.),
                )),
                ..Default::default()
            },
            |ui| {
                app.session_manage(ui, 1.);
            },
        );
        out.textures_delta.clear();
        let manage = painted_text(&out);
        assert_eq!(manage.contains("从当前历史分叉"), is_repo, "{manage}");
        let workspace_session = index != chat_session;
        assert_eq!(
            manage.contains("当前工作区规则与索引"),
            workspace_session,
            "{manage}"
        );
    }

    // The merge control exists only for a repository session that owns a
    // worktree, and never for a plain node or Chat.
    let tree: crate::session_worktree::Worktree = serde_json::from_value(serde_json::json!({
        "path": "/tmp/ziel-test-tree",
        "branch": "ziel/test-tree",
        "id": 99,
        "root": "/tmp/ziel-test-repo",
        "destination_ref": "refs/heads/main",
        "registration": "registration"
    }))
    .unwrap();
    app.book.sessions[repo_session].worktree = Some(tree.clone());
    app.selected = repo_session;
    assert!(
        app.composer_input_buttons()
            .iter()
            .any(|button| button.id == "merge-worktree")
    );
    app.book.sessions[plain_session].worktree = Some(tree);
    app.selected = plain_session;
    assert!(
        !app.composer_input_buttons()
            .iter()
            .any(|button| button.id == "merge-worktree")
    );
    app.selected = chat_session;
    assert!(
        !app.composer_input_buttons()
            .iter()
            .any(|button| button.id == "merge-worktree")
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn startup_applies_existing_toml_and_generates_a_mirror_when_missing() {
    let ctx = egui::Context::default();
    let mut io = crate::config_file::ConfigIo::memory_watchable();
    io.write("version = 1\n[ui]\nlanguage = \"En\"\nfont_size = 19.0\n")
        .unwrap();
    let app = Harness::with_store(&ctx, Ok(session_store::memory()), io);
    assert_eq!(app.book.language, Lang::En);
    assert_eq!(app.book.font_size, 19.);
    assert!(app.controls.config.error.is_none());
    assert!(app.controls.config.applied.contains("language = \"En\""));

    let app = Harness::with_store(
        &ctx,
        Ok(session_store::memory()),
        crate::config_file::ConfigIo::memory_watchable(),
    );
    let generated = app.controls.config.io.read().unwrap().unwrap();
    assert!(generated.contains("version = 1"));
    assert!(generated.contains("[ui]"));
    assert!(!generated.contains("[[workspaces]]\n\n"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn config_editor_saves_only_valid_toml_and_keeps_previous_values_on_error() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let mut document = crate::config_doc::Document::from_book(&app.book);
    document.ui.font_size = 19.;
    document.ui.theme = crate::theme::ThemeKind::DefaultDark;
    let text = document.to_toml().unwrap();
    app.controls.config.editor = text.clone();
    app.save_config_from_editor(&ctx);
    assert_eq!(app.book.font_size, 19.);
    assert_eq!(app.theme_kind, crate::theme::ThemeKind::DefaultDark);
    let body = ctx
        .style_of(egui::Theme::Dark)
        .text_styles
        .get(&egui::TextStyle::Body)
        .map_or(0., |font| font.size);
    let expected = crate::theme::Typography::default().body * crate::theme::ui_font_scale(19.);
    assert!(
        (body - expected).abs() < 0.01,
        "config save must apply the global body size: {body} vs {expected}"
    );
    assert!(app.controls.config.error.is_none());
    assert_eq!(
        app.controls.config.io.read().unwrap().as_deref(),
        Some(text.as_str())
    );

    app.controls.config.editor = "version = 1\n[ui]\nfont_size = \"bad\"\n".into();
    app.save_config_from_editor(&ctx);
    assert_eq!(app.book.font_size, 19.);
    assert_eq!(
        app.controls.config.io.read().unwrap().as_deref(),
        Some(text.as_str())
    );
    assert!(app.controls.config.error.is_some());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn config_ai_output_waits_in_the_editor_until_explicit_save() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let original = app.book.font_size;
    let base = crate::config_doc::Document::from_book(&app.book)
        .to_toml()
        .unwrap();
    let proposed = base.replace("font_size = 16.0", "font_size = 19.0");
    assert_ne!(
        base, proposed,
        "the generated document must expose font_size"
    );
    app.controls.config.ai = Some(crate::config_ui::Assistant::finished_for_test(
        &proposed,
        &app.controls.config.editor,
        &base,
    ));
    app.controls.config.last_poll = -1.;
    app.poll_config(&ctx);
    assert_eq!(
        app.book.font_size, original,
        "AI output must not be applied before an explicit save"
    );
    assert_eq!(app.controls.config.editor, proposed.trim());
    assert!(app.controls.config.dirty());
    assert!(app.controls.config.ai.as_ref().unwrap().handled);

    app.save_config_from_editor(&ctx);
    assert_eq!(app.book.font_size, 19.);
    assert!(app.controls.config.ai.is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stale_or_invalid_ai_proposals_cannot_overwrite_newer_edits() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let book = Document::from_book(&app.book).to_toml().unwrap();
    let baseline = app.controls.config.editor.clone();
    let mut proposal = app.controls.config.editor.clone();
    proposal.push_str("\n# AI draft");
    app.controls.config.ai = Some(config_ui::Assistant::finished_for_test(
        &proposal, &baseline, &book,
    ));
    app.controls.config.editor.push_str("\n# newer user edit");
    let draft = app.controls.config.editor.clone();
    app.poll_config_ai(&ctx);
    assert_eq!(app.controls.config.editor, draft);
    assert_eq!(
        app.controls.config.error.as_deref(),
        Some(i18n::t(app.book.language, Key::ConfigProposalStale))
    );
    app.controls.config.ai = Some(config_ui::Assistant::finished_for_test(
        "not toml", &draft, &book,
    ));
    app.poll_config_ai(&ctx);
    assert_eq!(app.controls.config.editor, draft);
    assert!(app.controls.config.ai.as_ref().unwrap().error.is_some());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn external_config_changes_hot_reload_but_never_overwrite_a_dirty_editor() {
    let ctx = egui::Context::default();
    let mut app = Harness::with_store(
        &ctx,
        Ok(session_store::memory()),
        crate::config_file::ConfigIo::memory_watchable(),
    );
    let mut document = crate::config_doc::Document::from_book(&app.book);
    document.ui.font_size = 19.;
    let text = document.to_toml().unwrap();
    app.controls.config.io.write(&text).unwrap();
    app.controls.config.last_poll = -1.;
    app.poll_config(&ctx);
    assert_eq!(app.book.font_size, 19.);
    assert_eq!(app.controls.config.editor, text);
    assert!(app.controls.config.error.is_none());

    let applied = app.controls.config.applied.clone();
    app.controls
        .config
        .io
        .write("version = 1\n[ui]\nfont_size = \"bad\"\n")
        .unwrap();
    app.controls.config.last_poll = -1.;
    app.poll_config(&ctx);
    assert_eq!(app.book.font_size, 19.);
    assert!(app.controls.config.error.is_some());
    assert_ne!(app.controls.config.editor, applied);

    app.controls.config.editor = "my unsaved draft".into();
    let mut document = crate::config_doc::Document::from_book(&app.book);
    document.ui.font_size = 18.;
    let external = document.to_toml().unwrap();
    app.controls.config.io.write(&external).unwrap();
    app.controls.config.last_poll = -1.;
    app.poll_config(&ctx);
    assert_eq!(app.book.font_size, 19., "dirty edits block hot reload");
    assert_eq!(
        app.controls.config.pending_external.as_deref(),
        Some(external.as_str())
    );
    assert!(
        !app.controls
            .config
            .notice
            .as_deref()
            .unwrap_or_default()
            .is_empty()
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn config_tab_renders_the_editor_path_and_ai_assistant() {
    let ctx = egui::Context::default();
    let mut app = Harness::new(&ctx);
    let textures = load_art(&ctx, false);
    let art = test_art(&textures);
    app.controls.show_more = true;
    app.controls.tab = Tab::Config;
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100., 1400.));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| app.more_screen(ui, &art, bounds),
    );
    output.textures_delta.clear();
    let text = painted_text(&output);
    for label in [
        "配置文件",
        "编辑配置",
        "保存并应用",
        "AI 配置助手",
        "请 AI 修改",
    ] {
        assert!(text.contains(label), "missing {label}: {text}");
    }
    assert!(app.controls.config.editor.contains("version = 1"));
}
