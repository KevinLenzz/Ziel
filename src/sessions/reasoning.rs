//! Display-only reasoning shared by the job mailbox, history and chat UI.
//!
//! Only provider-reported data reaches this surface. An empty preview means the
//! provider reported reasoning but supplied no readable text. The preview is not
//! assistant answer text, and must never be replayed as chat history.

use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};

use crate::{
    Art,
    i18n::{self, Key, Lang},
};

const MAX_PREVIEW_BYTES: usize = 24 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Reasoning {
    text: String,
    truncated: bool,
}

impl Reasoning {
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Keep a bounded UTF-8 prefix even when the UI misses several frames.
    pub(crate) fn append(&mut self, text: &str) {
        if self.truncated {
            return;
        }
        let end = text.floor_char_boundary(MAX_PREVIEW_BYTES.saturating_sub(self.text.len()));
        self.text.push_str(&text[..end]);
        self.truncated = end != text.len();
    }
}

/// One frame's coalesced preview and the *latest* phase in that batch. Keeping
/// the phase with the preview preserves ordering when answer and reasoning
/// events arrive together (including interleaved thinking after tool calls).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Update {
    pub active: bool,
    pub output: Reasoning,
}

impl Update {
    pub(crate) fn merge(&mut self, newer: Self) {
        self.active = newer.active;
        self.output.append(&newer.output.text);
        self.output.truncated |= newer.output.truncated;
    }
}

pub(crate) fn show(ui: &mut Ui, art: &Art<'_>, lang: Lang, output: &Reasoning, active: bool) {
    ui.scope(|ui| {
        crate::roomy_style(ui.style_mut(), art.scale);
        ui.horizontal_top(|ui| {
            ui.add(art.widget_icon("reasoning"));
            let heading = if active {
                Key::ReasoningInProgress
            } else {
                Key::ReasoningDetails
            };
            if output.text.trim().is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if active {
                        ui.label(i18n::t(lang, heading));
                    }
                    ui.weak(i18n::t(lang, Key::ReasoningHidden));
                });
            } else {
                egui::CollapsingHeader::new(i18n::t(lang, heading))
                    .id_salt("provider-reasoning")
                    .default_open(false)
                    .show(ui, |ui| {
                        // Plain, selectable text: opening a provider trace must not
                        // fetch embedded images or interpret it as an action.
                        ui.add(egui::Label::new(&output.text).wrap().selectable(true));
                        if output.truncated {
                            ui.weak(i18n::t(lang, Key::ReasoningTruncated));
                        }
                    })
                    .header_response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(i18n::t(lang, Key::ReasoningSource));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reasoning_header_hides_details_until_open_and_stays_open_while_updated() {
        use egui::{Event, Modifiers, PointerButton, Rect, Shape, Vec2};

        let ctx = egui::Context::default();
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let render = |output: &Reasoning, active, events, time| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(450., 320.))),
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ui| show(ui, &art, Lang::En, output, active),
            );
            frame.textures_delta.clear();
            frame
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        text.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut preview = Reasoning::default();
        let hidden = render(&preview, true, vec![], 0.);
        assert!(hidden.iter().any(|(text, _)| text == "Reasoning hidden"));
        preview.append("First fragment. ");
        let collapsed = render(&preview, true, vec![], 0.1);
        assert!(
            !collapsed
                .iter()
                .any(|(text, _)| text.contains("First fragment"))
        );
        let pos = collapsed
            .iter()
            .find(|(text, _)| text == "Reasoning")
            .unwrap()
            .1;
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(
            &preview,
            true,
            vec![Event::PointerMoved(pos), click(true)],
            0.2,
        );
        render(&preview, true, vec![click(false)], 0.3);
        preview.append("New fragment.");
        let finished = render(&preview, false, vec![], 0.7);
        assert!(finished.iter().any(|(text, _)| text == "Reasoning details"));
        assert!(
            finished
                .iter()
                .any(|(text, _)| text == "First fragment. New fragment.")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn preview_never_resumes_after_a_utf8_truncation() {
        let mut update = Update {
            active: true,
            output: Reasoning::default(),
        };
        update.output.append(&"a".repeat(MAX_PREVIEW_BYTES - 1));
        let mut fragment = Update::default();
        fragment.output.append("思考");
        update.merge(fragment);
        update.output.append("z");
        assert_eq!(update.output.text.len(), MAX_PREVIEW_BYTES - 1);
        assert!(update.output.truncated);
        assert!(!update.active);
    }
}
