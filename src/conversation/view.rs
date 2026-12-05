use std::ops::Range;

use eframe::egui::{self, Align, Rect, Vec2};

use super::render::show_pending;
use super::*;

use crate::{
    Art, chat_margin,
    i18n::{self, Key, Lang},
    markdown::MarkdownCaches,
    session_store::StoredPair,
};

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
