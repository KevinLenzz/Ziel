use super::super::*;

impl Harness {
    pub(crate) fn conversation_index(&self) -> usize {
        self.selected
    }

    /// Latches a dock-separator gesture from its press frame. `resize_cursor`
    /// follows the current seam, which moves away from the press origin while
    /// dragging, so check only on the press and keep the latch until release.
    /// Formula overlays and background math work stay suppressed for the whole
    /// gesture; the separator is not a text selection.
    pub(crate) fn update_pane_resizing(&mut self, ctx: &egui::Context, scale: f32) {
        let (primary_down, separator_pressed) = ctx.input(|input| {
            (
                input.pointer.primary_down(),
                input.pointer.button_pressed(egui::PointerButton::Primary)
                    && input
                        .pointer
                        .press_origin()
                        .is_some_and(|origin| self.panes.resize_cursor(origin, scale).is_some()),
            )
        });
        if !primary_down {
            self.pane_resizing = false;
        } else if separator_pressed {
            self.pane_resizing = true;
        }
        self.math.set_selection_suppressed(self.pane_resizing);
    }

    /// Queues the target session's formulas ahead of the background warm-up.
    /// This runs before the transcript draws, so its visible formulas are
    /// already on the fast path when the first frame is painted.
    pub(crate) fn promote_visible_math(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        let thread = self.book.sessions[self.selected].thread().id;
        if self.warmed_thread == Some(thread) {
            return;
        }
        self.warmed_thread = Some(thread);
        if !self.conversations[self.selected].loaded {
            return;
        }
        let font_size = answer_body_size(art.font_scale);
        let ppp = ctx.pixels_per_point();
        let math = std::rc::Rc::clone(&self.math);
        let mermaid = &mut self.mermaid;
        for pair in &self.conversations[self.selected].pairs {
            for text in [&pair.question, &pair.answer] {
                math.prefetch_text(
                    text,
                    art.colors.ink,
                    ppp,
                    font_size,
                    math::MathPriority::Selected,
                );
                for source in markdown::mermaid_sources(text) {
                    mermaid.prefetch(ctx, art, &source);
                }
            }
        }
    }

    /// Warms one session step at a time while the app is idle. Measuring order
    /// decides which latest pages are read first; rendering order then favours
    /// the longest sessions.
    pub(crate) fn warm_math(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        if !self.math_warmup.enabled {
            return;
        }
        // Do not start new formula layout while the pointer is held; dock
        // separator drags must spend the UI thread on relayout, not warm-up.
        if ctx.input(|input| input.pointer.primary_down()) {
            return;
        }
        let now = ctx.input(|input| input.time);
        if now < self.math_warmup.next_at {
            return;
        }
        match self.math_warmup.phase {
            WarmupPhase::Measure => {
                let Some((_, thread)) = self.math_warmup.measure.pop() else {
                    self.math_warmup
                        .lengths
                        .sort_by_key(|item| std::cmp::Reverse(item.0));
                    self.math_warmup.render = std::mem::take(&mut self.math_warmup.lengths);
                    self.math_warmup.phase = WarmupPhase::Render;
                    return;
                };
                if let Ok(length) = self.store.len(thread) {
                    self.math_warmup.lengths.push((length, thread));
                }
                self.math_warmup.next_at = now + 0.05;
            }
            WarmupPhase::Render => {
                let Some((_, thread)) = self
                    .math_warmup
                    .render
                    .get(self.math_warmup.cursor)
                    .copied()
                else {
                    self.math_warmup.phase = WarmupPhase::Done;
                    return;
                };
                self.math_warmup.cursor += 1;
                if let Ok(end) = self.store.len(thread)
                    && let Ok(page) = self.store.page(thread, end, sessions::PAGE_SIZE)
                {
                    let font_size = answer_body_size(art.font_scale);
                    let ppp = ctx.pixels_per_point();
                    let math = std::rc::Rc::clone(&self.math);
                    let mermaid = &mut self.mermaid;
                    for pair in &page {
                        for text in [&pair.question, &pair.answer] {
                            math.prefetch_text(
                                text,
                                art.colors.ink,
                                ppp,
                                font_size,
                                math::MathPriority::Background,
                            );
                            for source in markdown::mermaid_sources(text) {
                                mermaid.prefetch(ctx, art, &source);
                            }
                        }
                    }
                }
                self.math_warmup.next_at = now + 0.05;
            }
            WarmupPhase::Idle | WarmupPhase::Done => {}
        }
    }

    pub(crate) fn effective_dark(&self) -> bool {
        self.theme_kind.dark()
    }

    pub(crate) fn palette(&self) -> Palette {
        self.theme_kind.palette()
    }

    pub(crate) fn chat(&mut self, ui: &mut egui::Ui, art: &Art<'_>, layout: WindowLayout) {
        let top = layout.top.max(HEADER);
        let chat = art.rect([layout.left, top, layout.chat_width(), layout.size.y - top]);
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("chat").max_rect(chat),
            |ui| {
                ui.shrink_clip_rect(chat);
                self.ensure_history();
                self.promote_visible_math(ui.ctx(), art);
                // The panel must reserve the full natural composer height; otherwise its
                // action row is laid out below the window and clipped.
                let queue_height = self.queue_height(art, chat.height());
                let queue_space = if queue_height > 0. {
                    queue_height + ui.spacing().item_spacing.y
                } else {
                    0.
                };
                let composer_height =
                    (self.composer_natural_height(ui, art) + queue_space).min(chat.height());
                let composer = egui::Panel::bottom("composer")
                    .frame(egui::Frame::NONE)
                    .exact_size(composer_height)
                    .show(ui, |ui| {
                        self.composer_with_queue(ui, art, chat.height(), queue_height)
                    });
                if (composer.response.rect.bottom() - chat.bottom()).abs() > 1. {
                    // A bottom panel anchors using its previous measured height.
                    ui.ctx().request_repaint();
                }
                let index = self.conversation_index();
                let thread = self.book.sessions[index].thread().id;
                // When the pane is shorter than the composer, the panel may claim the whole
                // chat rect. Clip the transcript to the area above it (zero height means no
                // room for messages), so text can never show through the transparent input
                // area as "half covered, half visible".
                let content = Rect::from_min_max(
                    chat.min,
                    Pos2::new(
                        chat.right(),
                        composer.response.rect.top().min(chat.bottom()),
                    ),
                );
                let pending = self
                    .controls
                    .pending
                    .get(&thread)
                    .map(session_ui::Pending::view);
                let action = if content.height() >= 24. * art.scale {
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .id_salt("conversation-area")
                            .max_rect(content),
                        |ui| {
                            ui.shrink_clip_rect(content);
                            ui.push_id(("conversation", thread), |ui| {
                                let mut caches = markdown::MarkdownCaches {
                                    markdown: &mut self.md_cache,
                                    mermaid: &mut self.mermaid,
                                    math: &self.math,
                                    code: &self.code,
                                    code_theme: self.book.code_theme,
                                    favicons: &mut self.favicons,
                                };
                                self.conversations[index].show(
                                    ui,
                                    art,
                                    self.image_job.is_none(),
                                    pending,
                                    &mut caches,
                                    self.book.language,
                                )
                            })
                            .inner
                        },
                    )
                    .inner
                } else {
                    None
                };
                match action {
                    Some((pair, PairAction::Share(action))) => {
                        self.share(ui.ctx(), action, Some(pair))
                    }
                    Some((pair, PairAction::Regenerate)) => {
                        if let Err(error) = self.regenerate(index, pair, ui.ctx()) {
                            self.status = Notice::Error(error.into());
                        }
                    }
                    Some((pair, PairAction::Edited)) => self.save_pair(index, pair),
                    Some((pair, PairAction::Remember)) => self.remember_pair(index, pair),
                    Some((_, PairAction::LoadEarlier)) => {
                        self.load_earlier(index);
                        ui.ctx().request_repaint();
                    }
                    Some((_, PairAction::StopPending)) => {
                        self.stop_pending(index, thread, ui.ctx())
                    }
                    Some((_, PairAction::OpenSource(url))) => {
                        if let Err(error) = reply_meta::open_url(&url) {
                            self.status = Notice::Error(error.into());
                        }
                    }
                    None => {}
                }
            },
        );
    }
}
