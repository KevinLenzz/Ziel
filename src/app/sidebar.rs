use super::super::*;

impl Harness {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        egui::Panel::bottom("profile")
            .exact_size(art.profile_footer_height())
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 0)))
            .show(ui, |ui| self.sidebar_footer(ui, art));
        ui.add_space(48. * art.scale);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(art.widget_icon("search"));
                    egui::Frame::NONE
                        .fill(art.colors.paper)
                        .stroke(egui::Stroke::new(2. * art.scale, art.colors.ink))
                        .corner_radius(0)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let filter =
                                        art.flow_button(ui, "filter", "filter", 24., "筛选对话");
                                    show_menu(&filter, art.scale, |ui| {
                                        ui.checkbox(&mut self.bookmark_filter, "仅显示书签")
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    });
                                    let search = ui.add(
                                        egui::TextEdit::singleline(&mut self.search)
                                            .desired_width(f32::INFINITY)
                                            .frame(egui::Frame::NONE)
                                            .margin(egui::Margin::ZERO)
                                            .font(FontId::proportional(18. * art.font_scale))
                                            .text_color(art.colors.ink)
                                            .hint_text(
                                                egui::RichText::new("Search")
                                                    .color(art.colors.muted),
                                            ),
                                    );
                                    let search = search.accessible_name(crate::i18n::t(
                                        self.book.language,
                                        Key::A11ySearch,
                                    ));
                                    clipboard::edit_menu(&search, art.scale);
                                },
                            );
                        });
                });
            });
        ui.add_space(6. * art.scale);
        egui::ScrollArea::vertical()
            .id_salt("sidebar-list")
            .auto_shrink([false; 2])
            .show(ui, |ui| self.sidebar_list(ui, art));
    }

    pub(crate) fn sidebar_list(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let ctx = ui.ctx().clone();
        let c = art.colors;
        let query = self.search.to_lowercase();
        if sidebar_header(
            ui,
            art,
            "Workspace",
            &mut self.workspace_open,
            Some((&mut self.workspace_sort, "最新消息时间")),
            HeaderCreate {
                session: "创建命名工作区",
                node: None,
                level: 0,
            },
            None,
        )
        .create
        {
            self.open_new_workspace();
        }
        if self.workspace_open {
            self.named_workspace_sections(ui, art, &query);
        }
        if sidebar_header(
            ui,
            art,
            "Chat",
            &mut self.chats_open,
            Some((&mut self.chat_sort, "时间")),
            HeaderCreate {
                session: "创建 Chat 会话",
                node: None,
                level: 0,
            },
            None,
        )
        .create
        {
            self.open_new_session(CHAT_CONTAINER);
        }
        if self.chats_open {
            // Chat rows are identified by their container, not by a fixed
            // number of seeded demo sessions. A fresh profile has one row and
            // users can add or delete rows at any time.
            let mut order: Vec<usize> = (0..self.book.sessions.len())
                .filter(|&index| self.book.sessions[index].is_chat())
                .collect();
            match self.chat_sort {
                Sort::Time => {}
                Sort::Status => {
                    order.sort_by_key(|&index| match self.conversations[index].task_status {
                        TaskStatus::Working => 0,
                        TaskStatus::Queued => 1,
                        TaskStatus::WaitingForUser => 2,
                        TaskStatus::Completed { seen: false, .. } => 3,
                        TaskStatus::Completed { seen: true, .. } => 4,
                        TaskStatus::Idle => 5,
                        TaskStatus::Stopped => 6,
                    })
                }
                Sort::Language => {
                    order.sort_by_key(|&index| self.book.sessions[index].title.to_lowercase());
                }
            }
            for i in order {
                let Some(session) = self.book.sessions.get(i) else {
                    continue;
                };
                if !session.is_chat()
                    || session.archived
                    || !session.title.to_lowercase().contains(&query)
                    || (self.bookmark_filter && !session.thread().has_bookmarks())
                {
                    continue;
                }
                let row_height = art.sidebar_row_height(33.);
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_height),
                    Sense::hover(),
                );
                let frame = art.sidebar_row_frame(row);
                let icon_size = Vec2::splat(24. * art.scale);
                let (handle_rect, archive_rect) = archive_slots(art, row);
                let selected = self.selected_chats.contains(&i);
                let active = self.selected == i;
                let hovered = ctx.pointer_hover_pos().is_some() && ui.rect_contains_pointer(row);
                let status_tip = session_status::tooltip(
                    self.conversations[i].task_status,
                    self.conversations[i].llm_connection,
                );
                let response = ui
                    .interact(
                        frame,
                        ui.scope_id().with(("chat", i)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::tree_item(
                    &response,
                    &session.title,
                    selected || active,
                    1,
                    None,
                    None,
                );
                crate::a11y::describe(&response, &status_tip);
                let press_delta = ctx.input(|input| {
                    input
                        .pointer
                        .press_origin()
                        .zip(input.pointer.interact_pos())
                        .filter(|_| input.pointer.primary_down())
                        .map(|(origin, position)| position - origin)
                });
                if let Some(start) = archive_drag_start(ui, row, self.archive_swipe.is_none()) {
                    let rows = if self.selected_chats.contains(&i) && self.selected_chats.len() > 1
                    {
                        self.selected_chats.clone()
                    } else {
                        vec![i]
                    };
                    self.archive_swipe = Some(ArchiveSwipe {
                        target: ArchiveTarget::Sessions(rows),
                        start,
                        offset: 0.,
                        release: None,
                    });
                }
                let swipe = self
                    .archive_swipe
                    .as_ref()
                    .filter(|swipe| swipe.affects_session(i));
                let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
                    let (offset, opacity, _) = swipe.motion(ctx.input(|input| input.time));
                    (offset, opacity, true)
                });
                let show_archive = selected || hovered || swiping;
                if response.clicked() && !press_delta.is_some_and(|delta| delta.x >= 1.) {
                    self.choose_chat(
                        i,
                        ctx.input(|input| input.modifiers.ctrl || input.modifiers.command),
                    );
                }
                let conversation = &self.conversations[i];
                let response = response.on_hover_text(status_tip);
                let highlighted = hovered || response.has_focus();
                let shift = Vec2::new(offset * art.scale, 0.);
                let row_frame = frame.translate(shift);
                let row_painter = archive_row_painter(ui, row, offset, opacity, art.scale);
                if selected {
                    row_painter.rect_filled(row_frame, art.radius(5.), c.paper);
                }
                art.sidebar_row_feedback(
                    &row_painter,
                    &response,
                    row_frame,
                    highlighted,
                    selected || swiping,
                );
                if show_archive {
                    art.paint_icon(&row_painter, "chevrons-right", handle_rect.translate(shift));
                    art.paint_icon(&row_painter, "archive", archive_rect.translate(shift));
                }
                session_status::paint_task(
                    &row_painter,
                    art,
                    Rect::from_center_size(
                        row_frame.left_center()
                            + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
                        icon_size,
                    ),
                    conversation.task_status,
                );
                let mut title_clip = frame;
                title_clip.set_right(handle_rect.left());
                if let Some(connection) = conversation.llm_connection {
                    let connection_rect = Rect::from_center_size(
                        title_clip.right_center() - Vec2::new(14. * art.scale, 0.),
                        icon_size,
                    );
                    title_clip.set_right(connection_rect.left());
                    session_status::paint_connection(
                        &row_painter,
                        art,
                        connection_rect.translate(shift),
                        connection,
                    );
                }
                let time = ctx.input(|input| input.time);
                art.sidebar_row_title_marquee(
                    &row_painter.with_clip_rect(title_clip.translate(shift)),
                    ui.make_persistent_id(("chat-title", self.book.sessions[i].threads[0].id)),
                    row_frame,
                    &self.book.sessions[i].title,
                    hovered,
                    time,
                );
            }
        }
    }

    pub(crate) fn sidebar_footer(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        // The sidebar is clipped at its own right edge, while the 36-point name
        // stays at the configured UI font size when the window (and with it the
        // sidebar) shrinks. Lay the row out from the right so the profile
        // controls always keep their slots; the avatar and name share what is
        // left, and the name truncates instead of pushing the lock button out.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            self.profile_controls(ui, art);
            // Reserve the avatar width before the name is measured, so the
            // truncating label cannot steal the avatar's slot. The name child is
            // left-to-right, keeping the text adjacent to the avatar.
            let avatar = 46. * art.scale;
            let gap = ui.spacing().item_spacing.x;
            let name_width = (ui.available_width() - avatar - gap).max(0.);
            ui.allocate_ui_with_layout(
                Vec2::new(name_width, ui.max_rect().height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("User")
                                .size(36. * art.font_scale)
                                .color(art.colors.ink),
                        )
                        .truncate(),
                    );
                },
            );
            ui.add(art.widget_image("avatar", 46.));
        });
    }

    /// Profile controls in right-to-left order, because the footer lays them
    /// out from the sidebar's right edge: the lock sits rightmost, then the
    /// theme toggle, then "more".
    pub(crate) fn profile_controls(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let lock_tip = if self.sidebar_pinned {
            "取消固定侧边栏"
        } else {
            "固定侧边栏"
        };
        let lock = art.flow_button(
            ui,
            "lock",
            if self.sidebar_pinned {
                "unlock"
            } else {
                "unlock-alt"
            },
            24.,
            lock_tip,
        );
        crate::a11y::toggle(&lock, lock_tip, self.sidebar_pinned);
        if lock.clicked() {
            self.sidebar_pinned = !self.sidebar_pinned;
        }
        if art
            .flow_button(
                ui,
                "theme",
                if self.effective_dark() {
                    "sun-alt"
                } else {
                    "sun"
                },
                24.,
                "切换浅色 / 深色",
            )
            .clicked()
        {
            self.toggle_light_dark(ui.ctx(), art);
        }
        let more = art.flow_button(ui, "profile-more", "more-horizontal", 24., "更多");
        if more.clicked() {
            self.controls.show_more = true;
            ui.ctx().request_repaint();
        }
    }

    /// Claims a right-click inside a terminal body before egui updates pointer
    /// state, so `egui_xterm`'s built-in context menu never opens. The click is
    /// remembered for the pane that draws this frame and handled there.
    pub(crate) fn capture_terminal_context_click(&mut self, raw: &mut egui::RawInput) {
        if self.terminal_pane_rects.is_empty() {
            return;
        }
        let panes = self.terminal_pane_rects.clone();
        let mut captured = None;
        raw.events.retain(|event| {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                ..
            } = event
                && let Some((id, _)) = panes.iter().find(|(_, rect)| rect.contains(*pos))
            {
                captured = Some((*id, *pos));
                false
            } else {
                true
            }
        });
        if let Some(click) = captured {
            self.terminal_context_click = Some(click);
            self.terminal_menu_fresh = true;
        }
    }

    /// Per-pane terminal connection editor. The draft lives in
    /// `terminal_drafts` and is edited in place, so every keystroke survives
    /// closing or cancelling the dialog and reopening the content menu; only
    /// applying drops the live session and reconnects on the next frame.
    pub(crate) fn terminal_settings_modal(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        use TerminalSettingsAction as Action;

        let Some(id) = self.terminal_settings else {
            return;
        };
        let lang = self.book.language;
        let mut apply = false;
        let mut cancel = false;
        let action = {
            let draft = self.terminal_drafts.entry(id).or_default();
            #[cfg(target_arch = "wasm32")]
            {
                draft.remote = true;
            }
            let output = egui::Modal::new(egui::Id::unique(("terminal-settings", id))).show(
                ui.ctx(),
                |ui| {
                    roomy_style(ui.style_mut(), art.scale);
                    ui.heading(i18n::t(lang, Key::TerminalSettingsTitle));
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        ui.radio_value(
                            &mut draft.remote,
                            false,
                            i18n::t(lang, Key::TerminalSettingsLocal),
                        );
                        ui.radio_value(
                            &mut draft.remote,
                            true,
                            i18n::t(lang, Key::TerminalSettingsRemote),
                        );
                    }
                    #[cfg(target_arch = "wasm32")]
                    ui.label(i18n::t(lang, Key::TerminalSettingsWasmOnly));
                    if draft.remote || cfg!(target_arch = "wasm32") {
                        let url_label = ui.label(i18n::t(lang, Key::TerminalGatewayUrl));
                        let url = ui.add(
                            egui::TextEdit::singleline(&mut draft.url).hint_text("wss://host/pty"),
                        );
                        let url = url.labelled_by(url_label.id);
                        clipboard::edit_menu(&url, art.scale);
                        crate::widgets::labeled_input(
                            ui,
                            i18n::t(lang, Key::TerminalGatewayProtocol),
                            |ui, label_id| {
                                egui::ComboBox::from_id_salt("terminal-gateway-protocol")
                                    .selected_text(draft.protocol.label())
                                    .show_ui(ui, |ui| {
                                        for protocol in terminal::GatewayProtocol::ALL {
                                            ui.selectable_value(
                                                &mut draft.protocol,
                                                protocol,
                                                protocol.label(),
                                            );
                                        }
                                    })
                                    .response
                                    .labelled_by(label_id);
                            },
                        );
                        let token_label = ui.label(i18n::t(lang, Key::TerminalGatewayToken));
                        let token = ui.add(
                            egui::TextEdit::singleline(&mut draft.token)
                                .password(true)
                                .hint_text("token"),
                        );
                        let token = token.labelled_by(token_label.id);
                        clipboard::edit_menu(&token, art.scale);
                        ui.weak(i18n::t(lang, Key::TerminalGatewayTokenHint));
                        ui.label(i18n::t(lang, Key::TerminalGatewaySecurity));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(i18n::t(lang, Key::TerminalGatewayApply))
                            .clicked()
                        {
                            apply = true;
                        }
                        if ui
                            .button(i18n::t(lang, Key::TerminalGatewayCancel))
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                },
            );
            if apply {
                let remote = draft.remote || cfg!(target_arch = "wasm32");
                draft.remote = remote;
                if remote && let Err(error) = terminal::validate_gateway_url(&draft.url) {
                    // Leave the dialog open for correction; the edited value is
                    // already in the map, so the next open restores it.
                    Action::Invalid(error)
                } else {
                    Action::Apply
                }
            } else if cancel || output.should_close() {
                Action::Close
            } else {
                Action::KeepOpen
            }
        };
        match action {
            Action::Apply => {
                self.terminals.remove(&id);
                self.terminal_settings = None;
                ui.ctx().request_repaint();
            }
            Action::Close => self.terminal_settings = None,
            Action::Invalid(error) => self.status = error.text(lang).into(),
            Action::KeepOpen => {}
        }
    }
}
