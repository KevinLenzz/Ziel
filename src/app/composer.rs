use super::super::*;

impl Harness {
    /// Height needed by the attachment chips row, the input row, both button rails
    /// and the reserved action row.
    pub(crate) fn composer_natural_height(&self, ui: &egui::Ui, art: &Art<'_>) -> f32 {
        const BUTTON: f32 = 24.;
        let spacing = ui.spacing().item_spacing;
        let button = BUTTON * art.scale;
        let tallest = self
            .composer_output_buttons()
            .len()
            .max(self.composer_input_buttons().len());
        let rail = tallest as f32 * button + tallest.saturating_sub(1) as f32 * spacing.y;
        let notice = (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
        let attachments = if self.composer_attachment_count() == 0 {
            0.
        } else {
            self.composer_attachment_row_height(ui, art) + spacing.y
        };
        let skills = if self.composer_skill_count() == 0 {
            0.
        } else {
            self.composer_attachment_row_height(ui, art) + spacing.y
        };
        let slash = if self.slash_active() {
            78. * art.scale + spacing.y
        } else {
            0.
        };
        2. * 6. * art.scale + slash + skills + attachments + rail + notice + spacing.y
    }

    /// One fixed row is enough for the chips because long selections scroll
    /// horizontally; wrapping into extra rows would make the composer height
    /// depend on file names and move the pane split while the user edits.
    pub(crate) fn composer_attachment_row_height(&self, ui: &egui::Ui, art: &Art<'_>) -> f32 {
        (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small) + 8. * art.scale)
    }

    #[cfg(test)]
    pub(crate) fn composer(&mut self, ui: &mut egui::Ui, art: &Art<'_>, max_height: f32) {
        let queue_height = self.queue_height(art, max_height);
        self.composer_with_queue(ui, art, max_height, queue_height);
    }

    pub(crate) fn composer_with_queue(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        max_height: f32,
        queue_height: f32,
    ) {
        self.sync_slash();
        const BUTTON: f32 = 24.;
        // Enter sends, Shift+Enter inserts a newline. Consume the plain-Enter key event
        // before the multiline TextEdit sees it so it does not also add a line break.
        let ctx = ui.ctx().clone();
        let mut send_after_edit = false;
        if self.draft_focused && !self.slash_active() {
            let plain_enter = |event: &egui::Event| {
                matches!(event, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. }
                    if !modifiers.shift && !modifiers.ctrl && !modifiers.command && !modifiers.alt)
            };
            if ctx.input(|input| input.events.iter().any(plain_enter)) {
                ctx.input_mut(|input| {
                    input.events.retain(|event| {
                        !matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::Enter,
                                pressed: true,
                                ..
                            }
                        )
                    })
                });
                // Defer the send until the multiline edit has consumed every
                // text event from this frame. Sending here would take the draft
                // before characters typed in the same input batch are inserted,
                // leaving them behind in the composer. Enter is consumed even
                // when the draft still looks empty because those text events
                // are applied later in this frame.
                send_after_edit = true;
            }
        }
        egui::Frame::NONE
            .inner_margin(chat_margin(6))
            .show(ui, |ui| {
                let spacing = ui.spacing().item_spacing;
                if queue_height > 0. {
                    self.show_message_queue(ui, art, queue_height);
                }
                let queue_space = if queue_height > 0. {
                    queue_height + spacing.y
                } else {
                    0.
                };
                let button = BUTTON * art.scale;
                let natural_edit = 6. * button + 5. * spacing.y;
                let left = self.composer_output_buttons();
                let right = self.composer_input_buttons();
                // The taller rail defines the natural composer height at normal sizes.
                let tallest = left.len().max(right.len());
                let natural_rail =
                    tallest as f32 * button + tallest.saturating_sub(1) as f32 * spacing.y;
                // Keep one action row reserved even when empty: the saved-image link
                // must not move the composer or change the pane split.
                let notice_height =
                    (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
                let notice_gap = notice_height + spacing.y;
                let frame = 6. * art.scale;
                let attachment_height = if self.composer_attachment_count() == 0 {
                    0.
                } else {
                    self.composer_attachment_row_height(ui, art)
                };
                let attachment_gap = if attachment_height > 0. {
                    attachment_height + spacing.y
                } else {
                    0.
                };
                let skill_height = if self.composer_skill_count() == 0 {
                    0.
                } else {
                    self.composer_attachment_row_height(ui, art)
                };
                let skill_gap = if skill_height > 0. {
                    skill_height + spacing.y
                } else {
                    0.
                };
                let slash_open = self.slash_active();
                let slash_gap = if slash_open {
                    78. * art.scale + spacing.y
                } else {
                    0.
                };
                let row_available = (max_height
                    - queue_space
                    - 2. * frame
                    - notice_gap
                    - attachment_gap
                    - skill_gap
                    - slash_gap)
                    .max(button);
                let row_height = row_available.min(natural_rail);
                let edit_height = natural_edit.min(row_height);
                if slash_open {
                    self.slash_cards(ui, art);
                }
                if skill_height > 0. {
                    self.composer_skills(ui, art, skill_height);
                }
                if attachment_height > 0. {
                    self.composer_attachments(ui, art, attachment_height);
                }
                // Flexbox: vertical main axis, horizontal cross axis. When the row is
                // compressed the button columns wrap and take width from the input instead
                // of growing past the composer.
                let rows = flex_rows(row_height, button, spacing.y);
                let left_width = flex_rail_width(flex_columns(left.len(), rows), button, spacing.x);
                let right_width =
                    flex_rail_width(flex_columns(right.len(), rows), button, spacing.x);
                let edit_width =
                    (ui.available_width() - left_width - right_width - 2. * spacing.x).max(0.);
                ui.horizontal_top(|ui| {
                    self.composer_buttons(
                        ui,
                        art,
                        &left,
                        BUTTON,
                        ComposerRail {
                            height: row_height,
                            width: left_width,
                            align_right: false,
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(edit_width, edit_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("draft")
                                .max_height(edit_height)
                                .min_scrolled_height(edit_height)
                                .auto_shrink([false; 2])
                                .show(ui, |ui| {
                                    let draft = ui.add(self.draft_edit(art));
                                    let draft = draft.accessible_name(crate::i18n::t(
                                        self.book.language,
                                        Key::A11yComposer,
                                    ));
                                    self.draft_focused = draft.has_focus();
                                    if self.focus_composer {
                                        draft.request_focus();
                                        self.draft_focused = true;
                                        self.focus_composer = false;
                                    }
                                    clipboard::edit_menu(&draft, art.scale);
                                });
                        },
                    );
                    self.composer_buttons(
                        ui,
                        art,
                        &right,
                        BUTTON,
                        ComposerRail {
                            height: row_height,
                            width: right_width,
                            align_right: true,
                        },
                    );
                });
                if send_after_edit && self.composer_has_content() {
                    self.send_draft(&ctx);
                }
                if self.saved_image.is_some() {
                    self.saved_image_notice(ui, art);
                }
            });
    }

    /// The composer sends when there is text or at least one attachment; a
    /// file-only message uses a neutral prompt in `attachments`.
    pub(crate) fn composer_has_content(&self) -> bool {
        !self.draft.trim().is_empty() || self.composer_attachment_count() > 0
    }

    pub(crate) fn composer_attachment_count(&self) -> usize {
        self.draft_attachment_count()
    }

    pub(crate) fn composer_skill_count(&self) -> usize {
        let thread = self.book.sessions[self.selected].thread().id;
        self.controls
            .selected_skills
            .get(&thread)
            .map_or(0, Vec::len)
    }

    /// Selected-skill chips behave like attachment chips: one scrollable row
    /// with a remove action, so selecting a skill is visible and reversible.
    pub(crate) fn composer_skills(&mut self, ui: &mut egui::Ui, art: &Art<'_>, height: f32) {
        let thread = self.book.sessions[self.selected].thread().id;
        let lang = self.book.language;
        let Some(list) = self.controls.selected_skills.get(&thread) else {
            return;
        };
        let mut remove = None;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                egui::ScrollArea::horizontal()
                    .id_salt(("skills", thread))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, name) in list.iter().enumerate() {
                                egui::Frame::NONE
                                    .fill(art.colors.sidebar)
                                    .stroke(egui::Stroke::new(1. * art.scale, art.colors.divider))
                                    .corner_radius(art.radius(9.))
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(name)
                                                    .font(egui::FontId::proportional(
                                                        theme::Typography::default().small
                                                            * art.font_scale,
                                                    ))
                                                    .color(art.colors.ink),
                                            );
                                            if art
                                                .flow_button(
                                                    ui,
                                                    "remove-skill",
                                                    "x",
                                                    16.,
                                                    i18n::t(lang, Key::SkillsRemove),
                                                )
                                                .clicked()
                                            {
                                                remove = Some(index);
                                            }
                                        });
                                    });
                            }
                        });
                    });
            },
        );
        if let Some(index) = remove
            && let Some(list) = self.controls.selected_skills.get_mut(&thread)
        {
            list.remove(index);
            if list.is_empty() {
                self.controls.selected_skills.remove(&thread);
            }
        }
    }

    /// Attachment chips above the input row. The row is horizontally scrollable
    /// instead of wrapping so its height stays constant and never resizes the
    /// pane split. Removal is applied after the draw to release the map borrow.
    pub(crate) fn composer_attachments(&mut self, ui: &mut egui::Ui, art: &Art<'_>, height: f32) {
        let thread = self.book.sessions[self.selected].thread().id;
        let lang = self.book.language;
        let Some(list) = self.controls.attachments.get(&thread) else {
            return;
        };
        let mut remove = None;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                egui::ScrollArea::horizontal()
                    .id_salt(("attachments", thread))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, attachment) in list.iter().enumerate() {
                                egui::Frame::NONE
                                    .fill(art.colors.sidebar)
                                    .stroke(egui::Stroke::new(1. * art.scale, art.colors.divider))
                                    .corner_radius(art.radius(9.))
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(chip_name(&attachment.name))
                                                    .font(egui::FontId::proportional(
                                                        theme::Typography::default().small
                                                            * art.font_scale,
                                                    ))
                                                    .color(art.colors.ink),
                                            )
                                            .on_hover_text(i18n::attachment_hover(
                                                lang,
                                                &attachment.name,
                                                attachment.bytes,
                                                attachment.truncated,
                                            ));
                                            let remove_clicked = ui
                                                .push_id(("attachment-chip", index), |ui| {
                                                    art.flow_button(
                                                        ui,
                                                        "remove",
                                                        "x",
                                                        16.,
                                                        i18n::t(lang, Key::AttachmentRemove),
                                                    )
                                                })
                                                .inner
                                                .clicked();
                                            if remove_clicked {
                                                remove = Some(index);
                                            }
                                        });
                                    });
                            }
                        });
                    });
            },
        );
        if let Some(index) = remove
            && let Some(list) = self.controls.attachments.get_mut(&thread)
        {
            list.remove(index);
            if list.is_empty() {
                self.controls.attachments.remove(&thread);
            }
        }
    }

    /// Opens the platform picker for the active thread. One picker at a time
    /// keeps repeated clicks from stacking desktop portals; the async browser
    /// path would otherwise overwrite the pending `onchange` handler.
    pub(crate) fn pick_attachments(&mut self, ctx: &egui::Context) {
        if self.controls.attach_pick.is_some() {
            return;
        }
        let thread = self.book.sessions[self.selected].thread().id;
        let title = i18n::t(self.book.language, Key::AttachmentPickerTitle);
        self.controls.attach_pick = Some((thread, attachments::pick(ctx.clone(), title)));
    }

    /// Polls the platform picker without blocking. `try_recv` is enough on the
    /// web too: the Blob read finishes inside `spawn_local` and requests a
    /// repaint. Results are stored under the thread that opened the picker.
    pub(crate) fn pick_skill_files(&mut self, ctx: &egui::Context) {
        if self.controls.skill_pick.is_some() {
            return;
        }
        self.controls.skill_pick = Some(attachments::pick(ctx.clone(), "导入 local skill"));
    }

    /// Converts selected text files into local-skill rows. Imported content is
    /// still editable in the Skills page and is not granted built-in trust.
    pub(crate) fn poll_skill_pick(&mut self) {
        let Some(receiver) = self.controls.skill_pick.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(outcome)) => {
                let lang = self.book.language;
                let mut imported = 0;
                for attachment in outcome.attachments {
                    if attachment.kind != attachments::AttachmentKind::Text
                        || attachment.text.trim().is_empty()
                    {
                        continue;
                    }
                    if self.book.local_skills.len() >= crate::skills::MAX_LOCAL_SKILLS {
                        self.status = "本地 skill 数量已达上限".into();
                        break;
                    }
                    let stem = attachment
                        .name
                        .rsplit_once('.')
                        .map_or(attachment.name.as_str(), |(stem, _)| stem)
                        .trim();
                    let base = if stem.is_empty() {
                        "imported-skill".to_owned()
                    } else {
                        stem.to_owned()
                    };
                    let mut name = base.clone();
                    let mut suffix = 2;
                    while self.book.local_skills.iter().any(|skill| {
                        skill.name.eq_ignore_ascii_case(&name)
                            || crate::skills::is_builtin_name(&name)
                    }) {
                        name = format!("{base}-{suffix}");
                        suffix += 1;
                    }
                    let mut body = attachment.text;
                    if body.len() > 64 * 1024 {
                        body.truncate(body.floor_char_boundary(64 * 1024));
                    }
                    self.book.local_skills.push(crate::sessions::LocalSkill {
                        name,
                        summary: "从本地文件导入".into(),
                        body,
                    });
                    imported += 1;
                }
                if imported == 0 {
                    self.status = i18n::t(lang, Key::SkillsImportEmpty).into();
                } else {
                    self.status = i18n::t(lang, Key::SkillsImportDone).into();
                    self.persist_sessions();
                }
                if let Some(error) = outcome.errors.first() {
                    self.status = Notice::Error(i18n::attachment_error(lang, error).into());
                }
            }
            Ok(Err(error)) => {
                self.status =
                    Notice::Error(i18n::attachment_error(self.book.language, &error).into());
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.controls.skill_pick = Some(receiver);
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.status = "导入 skill 的文件选择器意外结束".into();
            }
        }
    }

    pub(crate) fn poll_attachment_pick(&mut self) {
        let Some((thread, receive)) = self.controls.attach_pick.take() else {
            return;
        };
        match receive.try_recv() {
            Ok(outcome) => self.apply_attachment_pick(thread, outcome),
            Err(mpsc::TryRecvError::Empty) => {
                self.controls.attach_pick = Some((thread, receive));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                let lang = self.book.language;
                self.status = Notice::Error(i18n::t(lang, Key::AttachmentPickFailed).into());
            }
        }
    }

    pub(crate) fn apply_attachment_pick(&mut self, thread: u64, outcome: attachments::PickOutcome) {
        let lang = self.book.language;
        let (mut errors, added) = match outcome {
            Ok(outcome) => (outcome.errors, outcome.attachments),
            Err(error) => {
                self.status = Notice::Error(i18n::attachment_error(lang, &error).into());
                return;
            }
        };
        let mut list = self
            .controls
            .attachments
            .remove(&thread)
            .unwrap_or_default();
        for attachment in added {
            if list.len() >= attachments::MAX_FILES {
                errors.push(crate::attachments::AttachmentError::TooMany {
                    max: attachments::MAX_FILES,
                });
                break;
            }
            if list
                .iter()
                .any(|item| item.name == attachment.name && item.bytes == attachment.bytes)
            {
                continue;
            }
            list.push(attachment);
        }
        if !list.is_empty() {
            self.controls.attachments.insert(thread, list);
        }
        if let Some(error) = errors.first() {
            self.status = Notice::Error(i18n::attachment_error(lang, error).into());
        }
    }

    /// The draft editor. `desired_rows(1)` keeps the empty intrinsic height below the
    /// scroll viewport so no scrollbar shows before the user types; the surrounding
    /// `ScrollArea::min_scrolled_height` still holds the box open at `edit_height`, and the
    /// text grows (and scrolls) once the draft is long.
    pub(crate) fn draft_edit(&mut self, art: &Art<'_>) -> egui::TextEdit<'_> {
        let thread = self.book.sessions[self.selected].thread().id;
        egui::TextEdit::multiline(&mut self.draft)
            .id_salt(("draft-text", thread))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(3, 2))
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .font(FontId::proportional(18. * art.font_scale))
            .hint_text(
                egui::RichText::new("Edit message")
                    .font(FontId::proportional(18. * art.font_scale))
                    .color(art.colors.muted),
            )
    }

    pub(crate) fn saved_image_notice(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let Some((kind, artifact)) = &self.saved_image else {
            return;
        };
        let kind = *kind;
        let height = (22. * art.scale).max(ui.text_style_height(&egui::TextStyle::Small));
        let mut dismiss = false;
        let mut failure = None;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                if let Some(error) = image_link(ui, kind, artifact) {
                    failure = Some(error);
                }
                if art
                    .flow_button(
                        ui,
                        "dismiss-saved-image",
                        "x",
                        18.,
                        i18n::t(self.book.language, Key::DismissSavedImage),
                    )
                    .clicked()
                {
                    dismiss = true;
                }
            },
        );
        if let Some(error) = failure {
            self.status = error.into();
        }
        if dismiss {
            self.saved_image = None;
        }
    }

    pub(crate) fn composer_output_buttons(&self) -> [ComposerButton; 3] {
        [
            ComposerButton {
                id: "share-session",
                icon: "share",
                tip: "分享会话",
                action: ComposerAction::Share,
            },
            ComposerButton {
                id: "crop",
                icon: "crop",
                tip: screenshot_label(),
                action: ComposerAction::Screenshot,
            },
            ComposerButton {
                id: "mute",
                icon: if self.muted {
                    "volume-x"
                } else {
                    "volume-x-alt"
                },
                tip: "切换会话提示音",
                action: ComposerAction::Mute,
            },
        ]
    }

    pub(crate) fn composer_input_buttons(&self) -> Vec<ComposerButton> {
        let lang = self.book.language;
        let demo = self.book.sessions[self.selected].config.is_local_demo();
        let (voice_icon, voice_tip) = match &self.voice {
            VoiceInput::Idle => ("mic", Key::VoiceMicIdle),
            VoiceInput::Starting { .. } => ("loader-circle", Key::VoiceMicStarting),
            VoiceInput::Recording { .. } => ("square", Key::VoiceMicRecording),
            VoiceInput::Stopping { .. } => ("loader-circle", Key::VoiceMicStopping),
            VoiceInput::Transcribing { .. } => ("loader-circle", Key::VoiceMicTranscribing),
        };
        let mut buttons = vec![
            ComposerButton {
                id: "mic",
                icon: voice_icon,
                tip: i18n::t(lang, voice_tip),
                action: ComposerAction::Mic,
            },
            ComposerButton {
                id: "send",
                icon: "arrow-up-circle",
                tip: self.send_tip(),
                action: ComposerAction::Send,
            },
            ComposerButton {
                id: "attach",
                icon: "plus-circle",
                tip: i18n::t(
                    lang,
                    if demo {
                        Key::AttachmentAddDemo
                    } else {
                        Key::AttachmentAdd
                    },
                ),
                action: ComposerAction::Attach,
            },
            ComposerButton {
                id: "ai-config",
                icon: "sliders-horizontal",
                tip: "对话 AI 配置",
                action: ComposerAction::AiConfig,
            },
            ComposerButton {
                id: "session-manage",
                icon: "git-branch",
                tip: if self.book.is_repo_session(self.selected) {
                    "会话管理（分支／委派／同伴）"
                } else {
                    "会话管理（委派／同伴）"
                },
                action: ComposerAction::Manage,
            },
            ComposerButton {
                id: "summary",
                icon: "file-text",
                tip: "手动摘要（本地摘录，不删除历史）",
                action: ComposerAction::Summary,
            },
        ];
        if self.book.is_repo_session(self.selected)
            && self.book.sessions[self.selected].worktree.is_some()
        {
            buttons.push(ComposerButton {
                id: "merge-worktree",
                icon: "git-merge",
                tip: "手动合并此会话的 worktree",
                action: ComposerAction::Merge,
            });
        }
        buttons
    }

    /// Flexbox rail: vertical main axis, wrap into horizontal columns. The first column
    /// stays on the outer edge; extra columns grow inward and take width from the input.
    pub(crate) fn composer_buttons(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        buttons: &[ComposerButton],
        size: f32,
        rail: ComposerRail,
    ) {
        if buttons.is_empty() {
            return;
        }
        let spacing = ui.spacing().item_spacing;
        let button = size * art.scale;
        let rows = flex_rows(rail.height, button, spacing.y);
        let columns = flex_columns(buttons.len(), rows);
        ui.allocate_ui_with_layout(
            Vec2::new(rail.width, rail.height),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                let order: Vec<usize> = if rail.align_right {
                    (0..columns).rev().collect()
                } else {
                    (0..columns).collect()
                };
                for column in order {
                    ui.allocate_ui_with_layout(
                        Vec2::new(button, rail.height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let start = column * rows;
                            let end = (start + rows).min(buttons.len());
                            if start >= end {
                                return;
                            }
                            for spec in &buttons[start..end] {
                                let response =
                                    art.flow_button(ui, spec.id, spec.icon, size, spec.tip);
                                if spec.action == ComposerAction::Mute {
                                    crate::a11y::toggle(&response, spec.tip, self.muted);
                                } else if spec.action == ComposerAction::Send
                                    && !self.composer_has_content()
                                {
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            false,
                                            spec.tip,
                                        )
                                    });
                                }
                                self.composer_action(ui.ctx(), art.scale, *spec, &response);
                            }
                        },
                    );
                }
            },
        );
    }

    pub(crate) fn composer_action(
        &mut self,
        ctx: &egui::Context,
        scale: f32,
        spec: ComposerButton,
        response: &egui::Response,
    ) {
        match spec.action {
            ComposerAction::Share => {
                if let Some(action) = share_menu(
                    response,
                    ShareScope::Session,
                    self.image_job.is_none(),
                    scale,
                ) {
                    self.share(ctx, action, None);
                }
            }
            ComposerAction::Screenshot => {
                if response.clicked() {
                    self.request_window_screenshot(ctx);
                }
            }
            ComposerAction::Mute => {
                if response.clicked() {
                    self.muted = !self.muted;
                }
            }
            ComposerAction::Mic => {
                if response.clicked() {
                    self.toggle_voice(ctx);
                }
            }
            ComposerAction::Send => {
                if response.clicked() && self.composer_has_content() {
                    self.send_draft(ctx);
                }
            }
            ComposerAction::Attach => {
                if response.clicked() {
                    self.pick_attachments(ctx);
                }
            }
            ComposerAction::AiConfig => self.config_menu(response, scale),
            ComposerAction::Manage => {
                if response.clicked() {
                    self.controls.dialog = Some(Dialog::Manage);
                }
            }
            ComposerAction::Summary => {
                if response.clicked() {
                    self.compact_context();
                }
            }
            ComposerAction::Merge => {
                if response.clicked() {
                    if !session_worktree::available() {
                        self.status = "浏览器不能合并本机 Git worktree，请使用原生 Ziel".into();
                    } else if self.book.sessions[self.selected].worktree.is_none() {
                        self.status = "当前会话没有独立 worktree".into();
                    } else {
                        self.controls.dialog = Some(Dialog::Merge {
                            session: self.selected,
                        });
                    }
                }
            }
        }
    }

    pub(crate) fn share(&mut self, ctx: &egui::Context, action: ShareAction, pair: Option<usize>) {
        let all;
        let pairs = &self.conversations[self.conversation_index()].pairs;
        let pairs = match pair {
            Some(index) => match pairs.get(index) {
                Some(pair) => std::slice::from_ref(pair),
                None => return,
            },
            None if matches!(action, ShareAction::Text | ShareAction::Markdown) => {
                let thread = self.book.sessions[self.selected].thread().id;
                let loaded = self
                    .store
                    .len(thread)
                    .and_then(|end| self.store.page(thread, end, end));
                let pairs = match loaded {
                    Ok(pairs) => pairs,
                    Err(error) => {
                        self.status = format!("无法读取完整历史：{error}").into();
                        return;
                    }
                };
                all = pairs.into_iter().map(Pair::from).collect::<Vec<_>>();
                &all
            }
            None => pairs.as_slice(),
        };
        match action {
            ShareAction::Text => {
                ctx.copy_text(
                    pairs
                        .iter()
                        .map(|pair| format!("{}\n\n{}", pair.question, pair.answer))
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                );
                self.status = "已复制纯文本".into();
            }
            ShareAction::Markdown => {
                ctx.copy_text(
                    pairs
                        .iter()
                        .map(|pair| {
                            format!("## 问题\n\n{}\n\n## 回答\n\n{}", pair.question, pair.answer)
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n---\n\n"),
                );
                self.status = "已复制 Markdown".into();
            }
            ShareAction::Image => match pair {
                Some(_) => {
                    self.start_pair_export(ctx, pairs[0].question.clone(), pairs[0].answer.clone())
                }
                None => self.request_window_screenshot(ctx),
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start_pair_export(
        &mut self,
        ctx: &egui::Context,
        question: String,
        answer: String,
    ) {
        let (sender, receiver) = mpsc::channel();
        let fonts = self.fonts.clone();
        let colors = self.palette();
        let worker_ctx = ctx.clone();
        self.status = match std::thread::Builder::new().spawn(move || {
            let result = pair_export::save(fonts, colors, question, answer);
            let _ = sender.send(result);
            worker_ctx.request_repaint();
        }) {
            Ok(_) => {
                self.image_job = Some(ImageJob {
                    kind: ImageKind::Pair,
                    result: receiver,
                });
                ctx.request_repaint();
                "正在生成对话图…".into()
            }
            Err(error) => format!("无法开始生成对话图：{error}").into(),
        };
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn start_pair_export(
        &mut self,
        ctx: &egui::Context,
        question: String,
        answer: String,
    ) {
        self.status = match pair_export::export(ctx, self.palette(), question, answer) {
            Ok(image) => Notice::SavedImage(ImageKind::Pair, image),
            Err(error) => format!("生成对话图失败：{error}").into(),
        };
    }

    pub(crate) fn request_window_screenshot(&mut self, ctx: &egui::Context) {
        if self.image_job.is_some() {
            return;
        }
        let (sender, result) = mpsc::channel();
        self.image_job = Some(ImageJob {
            kind: ImageKind::Screenshot,
            result,
        });
        self.status = "正在截图…".into();
        let repaint = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
            egui::ScreenshotCallback::new(move |shot| {
                let _ = sender.send(image_output::save_screenshot(&shot));
                repaint.request_repaint();
            }),
        ));
    }

    pub(crate) fn poll_image_job(&mut self) {
        let Some(job) = &self.image_job else {
            return;
        };
        let operation = match job.kind {
            ImageKind::Pair => "生成对话图",
            ImageKind::Screenshot => "截图",
        };
        self.status = match job.result.try_recv() {
            Ok(Ok(path)) => Notice::SavedImage(job.kind, path),
            Ok(Err(error)) => format!("{operation}失败：{error}").into(),
            Err(mpsc::TryRecvError::Disconnected) => format!("{operation}意外中止").into(),
            Err(mpsc::TryRecvError::Empty) => return,
        };
        self.image_job = None;
    }
}
