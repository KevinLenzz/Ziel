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

/// Width of the label column shared by every settings row.
///
/// A fixed column is what makes stacked rows line up: with free-flowing labels
/// each field starts at a different x, so "端点" and "API 密钥" rows look
/// ragged. It is sized for the longest current label; a longer label would
/// overlap its field, so widen this when adding one.
pub(crate) fn label_column_width(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Body) * 7.).max(96.)
}

/// Width of the widest of `labels` at the body text size. Use it as the label
/// column for a group of rows whose labels differ in length (prompt titles,
/// archive entries) so the controls after them line up.
pub(crate) fn widest_label(
    ui: &egui::Ui,
    labels: impl IntoIterator<Item = impl AsRef<str>>,
) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    labels
        .into_iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(
                    label.as_ref().to_owned(),
                    font.clone(),
                    egui::Color32::WHITE,
                )
                .size()
                .x
        })
        .fold(0., f32::max)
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

/// A settings row with a leading label in a fixed column and one input field.
/// The label text and the field text are centered on the same axis; using
/// `ui.horizontal` directly makes the editor text sit several points below the
/// label.
///
/// The label column is what makes stacked rows line up: with free-flowing
/// labels each field starts at a different x, so "端点" and "API 密钥" rows
/// look ragged. The column is sized for the longest current label; a longer
/// label would overlap its field, so widen [`label_column_width`] when adding
/// one.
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
    let column = label_column_width(ui);
    labeled_row_with_column(ui, label, column, add_input)
}

/// A row with a leading label in a `column_width`-wide column and controls
/// after it. [`labeled_input`] uses the shared settings column; pass
/// [`widest_label`] when a group of rows has its own longer labels.
pub(crate) fn labeled_row_with_column<R>(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    column_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui, egui::Id) -> R,
) -> R {
    labeled_row(ui, button_row_height(ui), |ui| {
        let height = ui.spacing().interact_size.y;
        // Reserve the whole column before painting the label: a child `Ui`
        // only advances its parent by the space it actually used, so the label
        // itself cannot pad the row to the shared column width.
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(column_width, height), egui::Sense::hover());
        let mut column = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let label = column.add(egui::Label::new(label).wrap_mode(egui::TextWrapMode::Extend));
        // Give the contents the rest of the row. Without this a field that
        // asks for infinite width would wrap onto its own line and drop the
        // label above it. `available_size_before_wrap` is the space left on
        // this row; `available_width` would report the whole row and wrap.
        let rest = ui.available_size_before_wrap().x.max(0.);
        ui.allocate_ui_with_layout(
            egui::vec2(rest, height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| add_contents(ui, label.id),
        )
        .inner
    })
}

/// Reserves a fixed-width slot inside a row and lays widgets out in it. Use it
/// for the variable-width chips between a row's label and its buttons, so the
/// buttons still line up across rows.
pub(crate) fn fixed_slot<R>(
    ui: &mut egui::Ui,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let height = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut slot = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add_contents(&mut slot)
}

/// Width of the widest chip row in a list, including the spacing between
/// chips. Pass it to [`fixed_slot`] so every row's trailing buttons line up.
pub(crate) fn widest_chip_row(ui: &egui::Ui, rows: &[Vec<String>]) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let spacing = ui.spacing().item_spacing.x;
    rows.iter()
        .map(|chips| {
            chips
                .iter()
                .map(|chip| {
                    ui.painter()
                        .layout_no_wrap(chip.clone(), font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                })
                .sum::<f32>()
                + spacing * chips.len().saturating_sub(1) as f32
        })
        .fold(0., f32::max)
}

/// A row of buttons or secondary controls that belongs to the fields above it.
/// The contents start in the field column, so a button row lines up with the
/// inputs instead of hanging off the left edge.
pub(crate) fn labeled_actions<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let indent = label_column_width(ui) + ui.spacing().item_spacing.x;
    labeled_row(ui, button_row_height(ui), |ui| {
        ui.add_space(indent);
        add_contents(ui)
    })
}

/// A settings card: the egui group frame with roomier padding, so the rows
/// inside a provider/adapter block do not touch the border.
pub(crate) fn settings_card<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let frame = egui::Frame::group(ui.style()).inner_margin(egui::Margin::symmetric(14, 12));
    frame.show(ui, add_contents).inner
}

/// Wraps one settings page body with roomier row spacing and padding. Stacked
/// settings rows are denser than the rest of the app, so the page adds air
/// between rows and keeps content off the pane edges.
pub(crate) fn settings_page<R>(
    ui: &mut egui::Ui,
    scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12., 12.) * scale;
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: (8. * scale) as i8,
                right: (8. * scale) as i8,
                top: 0,
                bottom: (16. * scale) as i8,
            })
            .show(ui, add_contents)
            .inner
    })
    .inner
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

    /// Rows with different label lengths must still start their fields at the
    /// same x; otherwise a settings page looks ragged.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn labeled_inputs_share_one_field_column() {
        let ctx = egui::Context::default();
        crate::theme::apply_ui_font_size(&ctx, crate::theme::DEFAULT_UI_FONT_SIZE);
        let mut short = String::new();
        let mut long = String::new();
        let lefts = std::cell::Cell::new((0., 0.));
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
                let short_left = labeled_input(ui, "端点", |ui, label_id| {
                    let field = ui.add(egui::TextEdit::singleline(&mut short));
                    field.labelled_by(label_id).rect.left()
                });
                let long_left = labeled_input(ui, "API 密钥", |ui, label_id| {
                    let field = ui.add(egui::TextEdit::singleline(&mut long));
                    field.labelled_by(label_id).rect.left()
                });
                lefts.set((short_left, long_left));
            },
        );
        out.textures_delta.clear();
        let (short_left, long_left) = lefts.get();
        assert!(
            (short_left - long_left).abs() < 0.5,
            "fields must start at the same x: {short_left} vs {long_left}"
        );
    }
}
