use std::ops::Range;

use eframe::egui::{self, Align, Color32, Rect, Vec2};

use crate::{
    Art, ShareAction, ShareScope, chat_margin, clipboard,
    i18n::{self, Key, Lang},
    icons,
    markdown::{self, MarkdownCaches},
    marker_rail::MarkerRail,
    reasoning,
    reply_meta::{self, SourceRef},
    session_status::{LlmConnection, TaskStatus},
    session_store::{ReplyVersion, StoredPair},
    share_menu,
};

pub(super) struct Pair {
    pub question: String,
    pub answer: String,
    reasoning: Option<reasoning::Reasoning>,
    pub bookmarked: bool,
    /// File names attached to this turn; contents live only in the send that
    /// produced it, so the transcript can still show what was attached.
    pub attachments: Vec<String>,
    pub created_at: Option<i64>,
    pub sources: Vec<SourceRef>,
    pub notices: Vec<crate::attachment_flow::ReplyNotice>,
    alternatives: Vec<ReplyVersion>,
    /// Newly generated historical versions are revealed in place for this visit.
    reveal_alternative: Option<usize>,
    hidden: bool,
    editing: bool,
}

impl Pair {
    pub fn new(question: impl Into<String>, answer: impl Into<String>) -> Self {
        Self {
            question: question.into(),
            answer: answer.into(),
            reasoning: None,
            bookmarked: false,
            attachments: Vec::new(),
            created_at: Some(reply_meta::now_unix()),
            sources: Vec::new(),
            notices: Vec::new(),
            alternatives: Vec::new(),
            reveal_alternative: None,
            hidden: false,
            editing: false,
        }
    }

    pub fn stored(&self) -> StoredPair {
        StoredPair {
            question: self.question.clone(),
            answer: self.answer.clone(),
            reasoning: self.reasoning.clone(),
            bookmarked: self.bookmarked,
            hidden: self.hidden,
            attachments: self.attachments.clone(),
            created_at: self.created_at,
            sources: self.sources.clone(),
            notices: self.notices.clone(),
            alternatives: self.alternatives.clone(),
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        image_available: bool,
        regenerating: bool,
        caches: &mut MarkdownCaches<'_>,
        lang: Lang,
    ) -> (MessageStarts, Option<PairAction>) {
        let mut changed = false;
        let mut starts = MessageStarts::default();
        let font = egui::FontId::proportional(18. * art.font_scale);
        let colors = art.colors;
        if self.editing {
            let question = ui.add(
                egui::TextEdit::multiline(&mut self.question)
                    .desired_width(f32::INFINITY)
                    .font(font.clone())
                    .hint_text("Question"),
            );
            let question = question.accessible_name(i18n::t(lang, Key::A11yQuestion));
            clipboard::edit_menu(&question, art.scale);
            let answer = ui.add(
                egui::TextEdit::multiline(&mut self.answer)
                    .desired_width(f32::INFINITY)
                    .font(font)
                    .hint_text("Answer"),
            );
            let answer = answer.accessible_name(i18n::t(lang, Key::A11yAnswer));
            clipboard::edit_menu(&answer, art.scale);
            starts.question = Some(question.rect.top());
            starts.answer = Some(answer.rect.top());
            changed = question.changed() || answer.changed();
        } else if !self.hidden {
            if !self.question.is_empty() || !self.attachments.is_empty() {
                starts.question = Some(
                    ui.with_layout(egui::Layout::right_to_left(Align::Min), |ui| {
                        egui::Frame::NONE
                            .fill(colors.sidebar)
                            .stroke(egui::Stroke::new(2., colors.ink))
                            .corner_radius(0)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width() * 0.8);
                                ui.vertical(|ui| {
                                    if !self.question.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&self.question)
                                                    .font(font.clone())
                                                    .color(colors.ink),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if !self.attachments.is_empty() {
                                        ui.label(
                                            egui::RichText::new(i18n::attachment_summary(
                                                lang,
                                                &self.attachments,
                                            ))
                                            .font(egui::FontId::proportional(
                                                crate::theme::Typography::default().small
                                                    * art.font_scale,
                                            ))
                                            .color(colors.muted),
                                        );
                                    }
                                });
                            });
                    })
                    .response
                    .rect
                    .top(),
                );
            }
            ui.add_space(12.);
            if let Some(reasoning) = &self.reasoning {
                reasoning::show(ui, art, lang, reasoning, false);
            }
            let answer = ui.horizontal_top(|ui| {
                ui.add(art.widget_icon("message-circle"));
                ui.vertical(|ui| {
                    // Replies are Markdown: headings, lists, code and links render
                    // structurally instead of showing raw syntax. The roomy style
                    // keeps the rendered body at the app's reading size.
                    ui.scope(|ui| {
                        crate::roomy_style(ui.style_mut(), art.scale);
                        markdown::show(ui, art, lang, caches, &self.answer);
                    });
                });
            });
            if !self.answer.is_empty() {
                starts.answer = Some(answer.response.rect.top());
            }
            if !self.notices.is_empty() {
                show_notices(ui, art, lang, &self.notices);
            }
            if !self.alternatives.is_empty() {
                self.show_alternatives(ui, art, caches, lang);
            }
        }
        // A failed attempt is retained as evidence, not an editable answer or
        // a candidate for User memory. Retry uses the restored composer draft.
        if regenerating || crate::attachment_flow::ReplyNotice::marks_failed_reply(&self.notices) {
            return (starts, None);
        }
        ui.add_space(10.);
        let action = ui
            .horizontal_wrapped(|ui| {
                let share = art.flow_button(ui, "share-pair", "share", 24., "分享这对问答");
                let mut action = share_menu(&share, ShareScope::Pair, image_available, art.scale)
                    .map(PairAction::Share);
                let visibility = if self.hidden {
                    "eye-off-alt"
                } else {
                    "eye-off"
                };
                let visibility_button =
                    art.flow_button(ui, "visibility", visibility, 24., "显示或隐藏问答");
                crate::a11y::toggle(&visibility_button, "显示或隐藏问答", self.hidden);
                if visibility_button.clicked() {
                    self.hidden = !self.hidden;
                    self.editing = false;
                    changed = true;
                }
                let bookmark = art.flow_button(ui, "bookmark", "bookmark", 24., "加入或取消书签");
                crate::a11y::toggle(&bookmark, "加入或取消书签", self.bookmarked);
                if bookmark.clicked() {
                    self.bookmarked = !self.bookmarked;
                    changed = true;
                }
                let edit_tip = if self.editing {
                    "完成编辑"
                } else {
                    "编辑问答"
                };
                let edit = art.flow_button(ui, "edit", "edit-3", 24., edit_tip);
                crate::a11y::toggle(&edit, edit_tip, self.editing);
                if edit.clicked() {
                    self.editing = !self.editing;
                    changed |= self.hidden;
                    self.hidden = false;
                }
                if !self.editing
                    && !self.hidden
                    && art
                        .flow_button(
                            ui,
                            "regenerate",
                            "rotate-cw",
                            24.,
                            i18n::t(lang, Key::Regenerate),
                        )
                        .clicked()
                {
                    action = Some(PairAction::Regenerate);
                }
                if !self.answer.is_empty()
                    && !self.hidden
                    && art
                        .flow_button(
                            ui,
                            "remember-pair",
                            "book-plus",
                            24.,
                            "将这对问答加入 User 记忆",
                        )
                        .clicked()
                {
                    action = Some(PairAction::Remember);
                }
                action.or(changed.then_some(PairAction::Edited))
            })
            .inner;
        let action = if self.hidden {
            action
        } else {
            let metadata = self.reply_metadata(ui, art, caches);
            metadata.or(action)
        };
        (starts, action)
    }

    fn show_alternatives(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        caches: &mut MarkdownCaches<'_>,
        lang: Lang,
    ) {
        let reveal = self.reveal_alternative.take();
        ui.scope(|ui| {
            crate::roomy_style(ui.style_mut(), art.scale);
            for (index, version) in self.alternatives.iter().enumerate().rev() {
                let title = format!("{} {}", i18n::t(lang, Key::ReplyAlternative), index + 1);
                egui::CollapsingHeader::new(title)
                    .id_salt(("reply-variant", index))
                    .open((reveal == Some(index)).then_some(true))
                    .show(ui, |ui| {
                        if let Some(reasoning) = &version.reasoning {
                            reasoning::show(ui, art, lang, reasoning, false);
                        }
                        markdown::show(ui, art, lang, caches, &version.answer);
                        if !version.notices.is_empty() {
                            show_notices(ui, art, lang, &version.notices);
                        }
                    });
            }
        });
    }

    /// Right-aligned timestamp and search-source icons under the answer body.
    /// The row is pre-sized to the icon height so egui centers the timestamp on
    /// the same axis as the icons instead of leaving it in the initial
    /// `interact_size` band.
    fn reply_metadata(
        &self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        caches: &mut MarkdownCaches<'_>,
    ) -> Option<PairAction> {
        if self.answer.is_empty() {
            return None;
        }
        if self.created_at.is_none() && self.sources.is_empty() {
            return None;
        }
        let icon = 16. * art.scale;
        let row_height = icon + 3. * art.scale;
        let mut opened = None;
        ui.add_space(2. * art.scale);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), row_height),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6. * art.scale;
                if let Some(created_at) = self.created_at {
                    let clock = reply_meta::format_time(created_at);
                    if !clock.is_empty() {
                        let full = reply_meta::format_time_full(created_at);
                        let text = egui::RichText::new(clock)
                            .font(egui::FontId::proportional(
                                crate::theme::Typography::default().small * art.font_scale,
                            ))
                            .color(art.colors.muted);
                        let time = ui.label(text);
                        if !full.is_empty() {
                            time.on_hover_text(full);
                        }
                    }
                }
                let ctrl = ui.input(|input| input.modifiers.ctrl || input.modifiers.command);
                for (index, source) in self.sources.iter().enumerate().rev() {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(icon, row_height), egui::Sense::click());
                    let favicon_rect = egui::Rect::from_min_size(rect.min, Vec2::splat(icon));
                    let hovered = response.hovered();
                    let url_uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
                    if let Some(texture) = art.textures.get("globe") {
                        ui.painter().image(
                            texture.id(),
                            favicon_rect,
                            url_uv,
                            egui::Color32::WHITE,
                        );
                    }
                    if let Some(texture) = caches.favicons.texture(ui.ctx(), &source.url) {
                        ui.painter().image(
                            texture.id(),
                            favicon_rect,
                            url_uv,
                            egui::Color32::WHITE,
                        );
                    }
                    if ui.clip_rect().contains_rect(favicon_rect) {
                        caches.favicons.record_overlay(
                            ui.scope_id().with(("source-favicon", index)).value(),
                            &source.url,
                            favicon_rect,
                        );
                    }
                    if ctrl && hovered {
                        let y = favicon_rect.bottom() + 1. * art.scale;
                        ui.painter().line_segment(
                            [
                                egui::pos2(favicon_rect.left(), y),
                                egui::pos2(favicon_rect.right(), y),
                            ],
                            egui::Stroke::new(1.5 * art.scale, ui.visuals().hyperlink_color),
                        );
                    }
                    let hover = if source.title.trim().is_empty() {
                        source.url.clone()
                    } else {
                        format!("{}\n{}", source.title.trim(), source.url)
                    };
                    let source_label = if source.title.trim().is_empty() {
                        source.url.as_str()
                    } else {
                        source.title.trim()
                    };
                    crate::a11y::link(&response, source_label, &source.url);
                    let a11y_click = ui.input(|input| {
                        input.has_accesskit_action_request(
                            response.id,
                            egui::accesskit::Action::Click,
                        )
                    });
                    let response = if ctrl {
                        response.on_hover_cursor(egui::CursorIcon::PointingHand)
                    } else {
                        response
                    };
                    let response = response.on_hover_text(hover);
                    if response.clicked() && (ctrl || a11y_click) {
                        opened = Some(PairAction::OpenSource(source.url.clone()));
                    }
                }
            },
        );
        opened
    }
}

impl From<StoredPair> for Pair {
    fn from(pair: StoredPair) -> Self {
        Self {
            question: pair.question,
            answer: pair.answer,
            reasoning: pair.reasoning,
            bookmarked: pair.bookmarked,
            attachments: pair.attachments,
            created_at: pair.created_at,
            sources: pair.sources,
            notices: pair.notices,
            alternatives: pair.alternatives,
            reveal_alternative: None,
            hidden: pair.hidden,
            editing: false,
        }
    }
}

#[derive(Default)]
struct MessageStarts {
    question: Option<f32>,
    answer: Option<f32>,
}

pub(super) enum PairAction {
    Share(ShareAction),
    Regenerate,
    Edited,
    Remember,
    LoadEarlier,
    StopPending,
    OpenSource(String),
}

/// An in-flight request: normal sends render at the end, regenerations inline.
#[derive(Clone, Copy)]
pub(super) struct PendingView<'a> {
    pub regenerates: Option<usize>,
    pub question: &'a str,
    pub attachments: &'a [String],
    pub progress: &'a str,
    pub notices: &'a [crate::attachment_flow::ReplyNotice],
    pub reasoning: Option<&'a reasoning::Update>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jump {
    Pair(usize),
    LatestQuestion,
    LatestAnswer,
    Bottom,
    FollowLatest,
}

#[derive(Default)]
pub(super) struct Conversation {
    pub pairs: Vec<Pair>,
    /// If the store rejected a failed turn, keep its last preview until the
    /// next accepted send. It has no transcript index or editable actions.
    pub unsaved_failure: Option<Pair>,
    pub task_status: TaskStatus,
    pub llm_connection: Option<LlmConnection>,
    pub first: usize,
    pub loaded: bool,
    jump: Option<Jump>,
    active: Option<usize>,
    marker_rail: MarkerRail,
    /// Sticky reading mode for this conversation; independent of the pending reply's lifetime.
    follow: bool,
}

impl Conversation {
    pub fn load_latest(&mut self, first: usize, pairs: Vec<StoredPair>) {
        self.first = first;
        self.pairs = pairs.into_iter().map(Pair::from).collect();
        self.loaded = true;
        self.jump.get_or_insert(Jump::Bottom);
    }

    pub fn prepend(&mut self, older: Vec<StoredPair>) {
        let count = older.len();
        self.first -= count;
        self.pairs.splice(..0, older.into_iter().map(Pair::from));
        let anchor = self.active.unwrap_or(0) + count;
        self.active = Some(anchor);
        self.navigate(Jump::Pair(anchor));
        self.marker_rail = MarkerRail::default();
    }

    pub fn append(&mut self, pair: Pair) {
        // Replacing the streamed preview with the saved turn is not a reading action.
        self.pairs.push(pair);
    }

    pub fn update_regeneration(&mut self, position: usize, saved: StoredPair, reveal: bool) {
        if let Some(pair) = position
            .checked_sub(self.first)
            .and_then(|index| self.pairs.get_mut(index))
        {
            *pair = saved.into();
            if reveal {
                pair.reveal_alternative = pair.alternatives.len().checked_sub(1);
            }
        }
    }

    pub fn follow_bottom(&mut self) {
        self.navigate(Jump::FollowLatest);
    }

    fn navigate(&mut self, jump: Jump) {
        self.follow = jump == Jump::FollowLatest;
        self.jump = Some(jump);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        image_available: bool,
        pending: Option<PendingView<'_>>,
        caches: &mut MarkdownCaches<'_>,
        lang: Lang,
    ) -> Option<(usize, PairAction)> {
        use egui::scroll_area::ScrollBarVisibility;

        let mut jump = self.jump.take();
        let prior = self.active;
        let count = self.pairs.len() + usize::from(self.unsaved_failure.is_some());
        let view_area = ui.available_rect_before_wrap();
        let wheel_up = ui.rect_contains_pointer(view_area)
            && ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(event,
                egui::Event::MouseWheel { delta, .. } if delta.y > 0.)
                })
            });
        if wheel_up {
            self.follow = false;
            if jump == Some(Jump::FollowLatest) {
                jump = None;
            }
        }
        let follow = self.follow;
        let (action, shortcuts) = ui
            .horizontal_top(|ui| {
                let rail_width = 34. * art.scale;
                let size = ui.available_size();
                let width = (size.x - rail_width - ui.spacing().item_spacing.x).max(0.);
                let (active, action, shortcuts) = ui
                    .allocate_ui_with_layout(
                        Vec2::new(width, size.y),
                        egui::Layout::top_down(Align::Min),
                        |ui| {
                            let scroll = egui::ScrollArea::vertical()
                                .id_salt("pairs")
                                .stick_to_bottom(follow)
                                .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                                .auto_shrink([false; 2])
                                .animated(false)
                                .content_margin(egui::Margin::ZERO)
                                .show_viewport(ui, |ui, view| {
                                    let origin = ui.max_rect().top();
                                    let mut spans = Vec::with_capacity(count);
                                    let mut action =
                                        (wheel_up && self.first > 0 && view.top() <= 1.)
                                            .then_some((0, PairAction::LoadEarlier));
                                    let mut latest = MessageStarts::default();
                                    egui::Frame::NONE.inner_margin(chat_margin(12)).show(
                                        ui,
                                        |ui| {
                                            ui.set_width(ui.available_width());
                                            if self.first > 0
                                                && ui.button("加载更早的历史").clicked()
                                            {
                                                action = Some((0, PairAction::LoadEarlier));
                                            }
                                            for (index, pair) in self
                                                .pairs
                                                .iter_mut()
                                                .chain(&mut self.unsaved_failure)
                                                .enumerate()
                                            {
                                                let absolute = self.first + index;
                                                let replay = pending.filter(|pending| {
                                                    pending.regenerates == Some(absolute)
                                                });
                                                let response = ui.push_id(absolute, |ui| {
                                                    let (mut starts, mut event) = pair.show(
                                                        ui,
                                                        art,
                                                        image_available,
                                                        replay.is_some(),
                                                        caches,
                                                        lang,
                                                    );
                                                    if let Some(replay) = replay {
                                                        ui.weak(i18n::t(lang, Key::Regenerating));
                                                        let (preview, stop) = ui
                                                            .push_id("regeneration", |ui| {
                                                                show_pending(
                                                                    ui, art, lang, replay, caches,
                                                                )
                                                            })
                                                            .inner;
                                                        starts.answer =
                                                            preview.answer.or(starts.answer);
                                                        if stop {
                                                            event = Some(PairAction::StopPending);
                                                        }
                                                    }
                                                    (starts, event)
                                                });
                                                let rect = response.response.rect;
                                                spans.push(
                                                    rect.top() - origin..rect.bottom() - origin,
                                                );
                                                let (starts, event) = response.inner;
                                                if let Some(event) = event {
                                                    action = Some((index, event));
                                                }
                                                if index + 1 == count {
                                                    latest = starts;
                                                }
                                                if index + 1 < count {
                                                    ui.add_space(18. * art.scale);
                                                }
                                            }
                                            if let Some(pending) = pending
                                                .filter(|pending| pending.regenerates.is_none())
                                            {
                                                if count > 0 {
                                                    ui.add_space(18. * art.scale);
                                                }
                                                // Match the saved pair's scope so a fold the user
                                                // opened while streaming survives completion.
                                                let (starts, stop) = ui
                                                    .push_id(self.first + count, |ui| {
                                                        show_pending(ui, art, lang, pending, caches)
                                                    })
                                                    .inner;
                                                latest.question =
                                                    starts.question.or(latest.question);
                                                latest.answer = starts.answer.or(latest.answer);
                                                if stop {
                                                    action = Some((count, PairAction::StopPending));
                                                }
                                            }
                                        },
                                    );
                                    let end = ui.min_rect().bottom();
                                    let natural_bottom = (end - origin - view.height()).max(0.);
                                    let target = match jump {
                                        Some(Jump::Pair(index)) => {
                                            spans.get(index).map(|span| origin + span.start)
                                        }
                                        Some(Jump::LatestQuestion) => latest.question,
                                        Some(Jump::LatestAnswer) => latest.answer,
                                        Some(Jump::Bottom | Jump::FollowLatest) => {
                                            Some(origin + natural_bottom)
                                        }
                                        None => None,
                                    };
                                    if let Some(top) = target {
                                        scroll_to_top(ui, top);
                                    }
                                    if !follow && natural_bottom > 0. {
                                        // Retain only the extra scroll range needed by an explicit anchor jump.
                                        // The bottom shortcut still targets the end of the actual messages.
                                        let extra = (target
                                            .map_or(view.top(), |top| top - origin)
                                            .max(view.top())
                                            - natural_bottom)
                                            .max(0.);
                                        if extra > 1. {
                                            ui.add_space(extra);
                                        }
                                    }
                                    let active = if natural_bottom == 0. {
                                        match jump {
                                            Some(Jump::Pair(index)) => Some(index),
                                            Some(
                                                Jump::LatestQuestion
                                                | Jump::LatestAnswer
                                                | Jump::Bottom
                                                | Jump::FollowLatest,
                                            ) => count.checked_sub(1),
                                            None => {
                                                prior.or_else(|| (!spans.is_empty()).then_some(0))
                                            }
                                        }
                                    } else {
                                        active_pair(&spans, view.top())
                                    };
                                    (active, action, latest, view.top(), natural_bottom)
                                });
                            let (active, action, latest, old_top, bottom) = scroll.inner;
                            if follow {
                                let top = scroll.state.clamped_offset().y;
                                // Let egui handle touch dragging and momentum. Once it has left
                                // the end, growing content must not re-engage sticky scrolling.
                                self.follow = top + 1. >= bottom;
                                if (top - old_top).abs() > 1. {
                                    ui.ctx().request_repaint();
                                }
                            }
                            let shortcuts =
                                (!self.follow && old_top + 1. < bottom).then_some(latest);
                            (active, action, shortcuts)
                        },
                    )
                    .inner;
                self.active = active;
                if let Some(active) = active {
                    let pick = ui
                        .allocate_ui_with_layout(
                            Vec2::new(rail_width, size.y),
                            egui::Layout::top_down(Align::Min),
                            |ui| self.marker_rail.show(ui, art, count, active),
                        )
                        .inner;
                    if let Some(pick) = pick {
                        self.navigate(Jump::Pair(pick));
                        ui.ctx().request_repaint();
                    }
                }
                (action, shortcuts)
            })
            .inner;
        if let Some(latest) = shortcuts {
            self.jump_shortcuts(ui, art, lang, view_area, latest);
        }
        action
    }

    fn jump_shortcuts(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        lang: Lang,
        view: Rect,
        latest: MessageStarts,
    ) {
        let destinations = [
            (
                Jump::LatestQuestion,
                "jump-question",
                Key::JumpLatestQuestion,
                latest.question.is_some(),
            ),
            (
                Jump::LatestAnswer,
                "jump-answer",
                Key::JumpLatestAnswer,
                latest.answer.is_some(),
            ),
            (
                Jump::Bottom,
                "jump-bottom",
                Key::JumpConversationBottom,
                true,
            ),
            (
                Jump::FollowLatest,
                "jump-follow",
                Key::FollowLatestOutput,
                true,
            ),
        ];
        const BUTTON: f32 = 32.;
        let side = BUTTON * art.scale;
        let count = destinations.len() as f32;
        let gap = ui.spacing().item_spacing.x;
        let size = Vec2::new(count * side + (count - 1.) * gap, side);
        let bottom_margin = 8. * art.scale;
        if view.width() < size.x || view.height() < size.y + bottom_margin {
            return;
        }
        let center = view.center_bottom() - Vec2::new(0., side / 2. + bottom_margin);
        let row = Rect::from_center_size(center, size);
        // This overlays the scroll viewport; toggling it must not resize the input or scroll viewport.
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("jump-shortcuts")
                .max_rect(row)
                .layout(egui::Layout::left_to_right(Align::Center)),
        );
        controls.shrink_clip_rect(view);
        controls.painter().rect_filled(
            row.expand(3. * art.scale),
            art.radius(8.),
            art.colors.paper,
        );
        for (target, icon, key, enabled) in destinations {
            let tip = i18n::t(lang, key);
            if controls
                .add_enabled_ui(enabled, |ui| art.flow_button(ui, icon, icon, BUTTON, tip))
                .inner
                .clicked()
            {
                self.navigate(target);
                ui.ctx().request_repaint();
            }
        }
    }
}

pub(super) fn jump_icons(
    ctx: &egui::Context,
    dark: bool,
) -> [(&'static str, egui::TextureHandle); 3] {
    let [user, assistant, bottom] = if dark {
        [(110, 177, 255), (208, 165, 255), (91, 218, 167)]
    } else {
        [(21, 91, 186), (126, 48, 176), (11, 114, 79)]
    }
    .map(|(r, g, b)| Color32::from_rgb(r, g, b));
    [
        (
            "jump-question",
            icons::arrow_to(ctx, "jump-question", icons::Icon::UserRound, user),
        ),
        (
            "jump-answer",
            icons::arrow_to(ctx, "jump-answer", icons::Icon::Bot, assistant),
        ),
        (
            "jump-bottom",
            icons::texture(ctx, icons::Icon::ArrowDownToLine, bottom),
        ),
    ]
}

fn show_notices(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    lang: Lang,
    notices: &[crate::attachment_flow::ReplyNotice],
) {
    ui.add_space(4.);
    ui.vertical(|ui| {
        for notice in notices {
            ui.label(
                egui::RichText::new(format!("! {}", i18n::reply_notice(lang, notice)))
                    .font(egui::FontId::proportional(
                        crate::theme::Typography::default().small * art.font_scale,
                    ))
                    .color(ui.visuals().warn_fg_color),
            );
        }
    });
}

/// Paint the in-flight turn and return its actual message anchors plus the stop action.
/// The reply target is not available until there is text above the loader.
fn show_pending(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    lang: Lang,
    pending: PendingView<'_>,
    caches: &mut MarkdownCaches<'_>,
) -> (MessageStarts, bool) {
    let mut starts = MessageStarts::default();
    let colors = art.colors;
    let font = egui::FontId::proportional(18. * art.font_scale);
    if pending.regenerates.is_none()
        && (!pending.question.is_empty() || !pending.attachments.is_empty())
    {
        starts.question = Some(ui.cursor().top());
        ui.with_layout(egui::Layout::right_to_left(Align::Min), |ui| {
            egui::Frame::NONE
                .fill(colors.sidebar)
                .stroke(egui::Stroke::new(2., colors.ink))
                .corner_radius(0)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() * 0.8);
                    ui.vertical(|ui| {
                        if !pending.question.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(pending.question)
                                        .font(font.clone())
                                        .color(colors.ink),
                                )
                                .wrap(),
                            );
                        }
                        if !pending.attachments.is_empty() {
                            ui.label(
                                egui::RichText::new(i18n::attachment_summary(
                                    lang,
                                    pending.attachments,
                                ))
                                .font(egui::FontId::proportional(
                                    crate::theme::Typography::default().small * art.font_scale,
                                ))
                                .color(colors.muted),
                            );
                        }
                    });
                });
        });
    }
    ui.add_space(12.);
    if let Some(reasoning) = pending.reasoning {
        reasoning::show(ui, art, lang, &reasoning.output, reasoning.active);
    }
    starts.answer = (!pending.progress.is_empty()).then(|| ui.cursor().top());
    let stop = ui
        .horizontal_top(|ui| {
            ui.add(art.widget_icon("message-circle"));
            ui.vertical(|ui| {
                if !pending.progress.is_empty() {
                    ui.scope(|ui| {
                        crate::roomy_style(ui.style_mut(), art.scale);
                        markdown::show_streaming(ui, art, lang, caches, pending.progress);
                    });
                }
                if !pending.notices.is_empty() {
                    show_notices(ui, art, lang, pending.notices);
                }
                let mut stop = false;
                ui.horizontal(|ui| {
                    let (rect, spinner) =
                        ui.allocate_exact_size(Vec2::splat(24. * art.scale), egui::Sense::hover());
                    crate::a11y::progress(&spinner, i18n::t(lang, Key::A11yGenerating));
                    let ctx = ui.ctx().clone();
                    let angle =
                        ctx.input(|i| (i.time.rem_euclid(1.) * std::f64::consts::TAU) as f32);
                    let size = rect.size().min_elem() * crate::ICON_GLYPH_RATIO;
                    let mut mesh = egui::Mesh::with_texture(art.textures["loader-circle"].id());
                    mesh.add_rect_with_uv(
                        Rect::from_center_size(rect.center(), Vec2::splat(size)),
                        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    mesh.rotate(egui::emath::Rot2::from_angle(angle), rect.center());
                    ui.painter().add(mesh);
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                    stop = ui.button("停止接收").clicked();
                });
                stop
            })
            .inner
        })
        .inner;
    (starts, stop)
}

fn scroll_to_top(ui: &egui::Ui, top: f32) {
    // egui subtracts item spacing when aligning a rectangle to the top.
    let point = egui::pos2(ui.max_rect().left(), top + ui.spacing().item_spacing.y);
    ui.scroll_to_rect(Rect::from_min_size(point, Vec2::ZERO), Some(Align::Min));
}

fn active_pair(spans: &[Range<f32>], viewport_top: f32) -> Option<usize> {
    let last = spans.len().checked_sub(1)?;
    Some(
        spans
            .partition_point(|span| span.end <= viewport_top)
            .min(last),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Palette, load_art, mermaid::MermaidCache};
    use egui::{
        Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Shape, TouchPhase,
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
                    let frame_action =
                        conversation.show(ui, &art, true, None, &mut caches, Lang::Zh);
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
}
