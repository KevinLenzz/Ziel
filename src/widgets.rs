//! Small layout helpers shared by settings pages and dialogs.
//!
//! `ui.horizontal` centers widget rectangles, not their text: a label and a
//! `TextEdit` end up with different glyph centers because the editor reserves
//! frame margin around its text. These helpers give a whole row one interaction
//! height and center every child in it, so labels, buttons and input text share
//! one horizontal text axis.

use eframe::egui;

/// Height of a styled button, including roomy line spacing. Also used as the
/// minimum interaction height for a settings row so labels and fields match.
pub(crate) fn button_row_height(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Button)
        + ui.spacing().extra_text_line_spacing
        + 2. * ui.spacing().button_padding.y)
        .max(ui.spacing().interact_size.y)
}

/// Runs `add_contents` in a horizontal row with a shared interaction height.
/// Prefer [`labeled_input`] for a leading label plus an input field, and this
/// function for a label followed by buttons or multiple controls.
pub(crate) fn labeled_row<R>(
    ui: &mut egui::Ui,
    row_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = row_height.max(ui.spacing().interact_size.y);
        ui.horizontal_wrapped(add_contents).inner
    })
    .inner
}

/// A settings row with a leading label and one input field. The label text and
/// the field text are centered on the same axis; using `ui.horizontal` directly
/// makes the editor text sit several points below the label.
///
/// The closure receives the label's [`egui::Id`] so it can call
/// [`egui::Response::labelled_by`] on the field. That wires the visible label to
/// the editable control in the accessibility tree instead of leaving an
/// unnamed text input. The closure's return value is forwarded, so callers can
/// still use `.changed()`.
pub(crate) fn labeled_input<R>(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    add_input: impl FnOnce(&mut egui::Ui, egui::Id) -> R,
) -> R {
    labeled_row(ui, button_row_height(ui), |ui| {
        let label = ui.label(label);
        add_input(ui, label.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn labeled_input_centers_label_and_field_text() {
        let ctx = egui::Context::default();
        crate::theme::apply_ui_font_size(&ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
        let mut value = "Value".to_owned();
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
                let changed = labeled_input(ui, "Label", |ui, label_id| {
                    let field = ui.add(egui::TextEdit::singleline(&mut value));
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                assert!(!changed, "a fresh input reports no change");
            },
        );
        out.textures_delta.clear();
        let center = |needle: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == needle => {
                        Some(text.visual_bounding_rect().center().y)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {needle:?}"))
        };
        let label = center("Label");
        let field = center("Value");
        assert!(
            (label - field).abs() < 0.5,
            "label and input text must share a center axis: {label} vs {field}"
        );
    }
}
