use super::render::show_notices;
use super::*;

use eframe::egui::{self, Align, Vec2};

use crate::{
    Art, ShareScope, clipboard,
    i18n::{self, Key, Lang},
    markdown::{self, MarkdownCaches},
    reply_meta,
    session_store::StoredPair,
    share_menu,
};

impl Pair {
    #[cfg(test)]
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

    pub(super) fn show(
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
