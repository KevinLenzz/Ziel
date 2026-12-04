//! Invisible selectable text laid over rasterized diagrams and formulas.
//!
//! The visible glyphs are pixels in a texture; egui can only select text it
//! knows as a galley. Painting a transparent galley over the image lets egui's
//! cross-widget selection (`multi_widget_text_select`) include the diagram or
//! formula while the pointer drags across surrounding Markdown text.
//!
//! Diagram labels use egui's per-character selection mesh with a translucent
//! fill, so only the selected characters get a background. A formula is a single
//! raster image whose source text does not share the visual glyph layout, so its
//! overlay paints only the horizontal span the pointer actually dragged over,
//! or the whole formula when a cross-line drag spans its row. A plain click
//! produces an empty range and therefore no background.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontId, Galley, Id, Pos2, Rect, Sense, Stroke, Ui, pos2};
use egui::text_selection::LabelSelectionState;

/// How an overlay visualizes its selection.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SelectionVisual<'a> {
    /// Use egui's per-character selection mesh (diagram labels).
    Glyphs,
    /// Paint only the glyph cells the pointer actually dragged over. The
    /// rectangles are in screen coordinates and must mirror the visible
    /// formula glyphs one by one (formulas).
    Cells(&'a [Rect]),
}

/// Registers `galley` as selectable text over `hit_rect`.
///
/// `galley_pos` is the top-left of the invisible text in screen coordinates.
/// `hit_rect` may be larger than the galley (e.g. the whole formula image), so
/// dragging anywhere over the rendered content selects the text.
/// `highlight_rect` is the raster area whose horizontal span decides which
/// cells are selected for [`SelectionVisual::Cells`].
pub(crate) fn overlay_galley(
    ui: &mut Ui,
    hit_rect: Rect,
    highlight_rect: Rect,
    visual: SelectionVisual<'_>,
    galley_pos: Pos2,
    galley: Arc<Galley>,
) {
    if hit_rect.width() <= 0.0 || hit_rect.height() <= 0.0 {
        return;
    }
    // Match egui's Label behavior: on touch screens, dragging scrolls rather
    // than selecting, so the overlay only senses a click there.
    let sense = if ui.input(|input| input.has_touch_screen()) {
        Sense::click()
    } else {
        Sense::click_and_drag()
    };
    let response = {
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        ui.interact(hit_rect, id, sense)
    };
    // The selectable glyphs are painted from a texture; expose the source text
    // so assistive clients can read diagrams/formulas instead of an unnamed
    // selection widget.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, galley.text()));
    let highlight = ui.style().visuals.selection.bg_fill;
    let previous_stroke = ui.style().visuals.selection.stroke;
    let previous_fill = ui.style().visuals.selection.bg_fill;
    ui.style_mut().visuals.selection.stroke = Stroke::NONE;
    ui.style_mut().visuals.selection.bg_fill = match visual {
        SelectionVisual::Glyphs => highlight,
        // The formula source sits in a thin strip at the top; hide it and paint
        // the glyph cells ourselves.
        SelectionVisual::Cells(_) => Color32::TRANSPARENT,
    };
    egui::text_selection::LabelSelectionState::label_text_selection(
        ui,
        &response,
        galley_pos,
        galley,
        Color32::TRANSPARENT,
        Stroke::NONE,
    );
    ui.style_mut().visuals.selection.stroke = previous_stroke;
    ui.style_mut().visuals.selection.bg_fill = previous_fill;

    if let SelectionVisual::Cells(cells) = visual
        && let Some(range) = drag_range(ui, &response, highlight_rect)
    {
        // Text selection highlights a whole character once the drag reaches
        // it, so test the horizontal overlap rather than the cell centre.
        for cell in cells {
            if cell.right() > range.left() && cell.left() < range.right() {
                ui.painter()
                    .rect_filled(*cell, egui::CornerRadius::same(2), highlight);
            }
        }
    }
}

/// Horizontal span the pointer dragged over `rect`, frozen when the button is
/// released. `None` for an empty click or when no selection includes the
/// overlay.
fn drag_range(ui: &Ui, response: &egui::Response, rect: Rect) -> Option<Rect> {
    let global_selection = ui
        .ctx()
        .plugin::<LabelSelectionState>()
        .lock()
        .has_selection();
    let frame = ui.ctx().cumulative_frame_nr();
    let press_frame_id = Id::unique("ziel-overlay-press-frame");
    if ui.input(|input| input.pointer.any_pressed()) {
        ui.memory_mut(|memory| memory.data.insert_temp(press_frame_id, frame));
    }
    let press_frame = ui
        .memory(|memory| memory.data.get_temp::<u64>(press_frame_id))
        .unwrap_or(0);
    let state_id = response.id.with("overlay-range");
    let (state_frame, was_involved, was_anchor, was_current, was_whole) = ui
        .memory(|memory| {
            memory
                .data
                .get_temp::<(u64, bool, f32, f32, bool)>(state_id)
        })
        .unwrap_or((0, false, 0., 0., false));
    let store = |ui: &Ui, involved: bool, anchor: f32, current: f32, whole: bool| {
        ui.memory_mut(|memory| {
            memory
                .data
                .insert_temp(state_id, (press_frame, involved, anchor, current, whole))
        });
    };
    if !global_selection {
        store(ui, false, 0., 0., false);
        return None;
    }
    let same_selection = state_frame == press_frame;
    let mut involved = same_selection && was_involved;
    let mut anchor = if same_selection { was_anchor } else { 0. };
    let mut current = if same_selection { was_current } else { 0. };
    // A formula covered by a cross-line drag is selected as a whole widget,
    // mirroring egui's handling of labels in the middle of a multi-widget
    // selection. Once set, the horizontal span must stay full even though the
    // pointer is now on another row.
    let mut whole = same_selection && was_whole;
    let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) else {
        store(ui, involved, anchor, current, whole);
        return None;
    };
    let pointer_down = ui.input(|input| input.pointer.primary_down());
    let released = ui.input(|input| input.pointer.any_released());
    let origin = ui.input(|input| input.pointer.press_origin());
    if response.is_pointer_button_down_on() {
        if !involved {
            involved = true;
            whole = false;
            anchor = origin
                .map_or(pointer.x, |position| position.x)
                .clamp(rect.left(), rect.right());
        }
    } else if pointer_down && !involved {
        if rect.contains(pointer) {
            involved = true;
            anchor = match origin {
                Some(position) if position.x < rect.center().x => rect.left(),
                Some(position) if position.x > rect.center().x => rect.right(),
                Some(position) => position.x.clamp(rect.left(), rect.right()),
                None => rect.left(),
            };
        } else if let Some(origin) = origin {
            // Quick drags between lines may not produce a pointer sample inside
            // the formula. When the selection starts before the formula and ends
            // after it (in reading order), or the reverse, treat the formula like
            // any widget in the middle of the selection and wash all glyph cells.
            if before_row(origin, rect) && after_row(pointer, rect) {
                involved = true;
                whole = true;
                anchor = rect.left();
                current = rect.right();
            } else if after_row(origin, rect) && before_row(pointer, rect) {
                involved = true;
                whole = true;
                anchor = rect.right();
                current = rect.left();
            }
        }
    }
    // Freeze the span on the release frame; pointer movement afterwards must
    // not grow the highlight of an already finished selection.
    if involved && (pointer_down || released) && !whole {
        current = pointer.x.clamp(rect.left(), rect.right());
    }
    store(ui, involved, anchor, current, whole);
    if !involved {
        return None;
    }
    let (left, right) = (anchor.min(current), anchor.max(current));
    if right - left < 1.0 {
        return None;
    }
    Some(Rect::from_min_max(
        pos2(left, rect.top()),
        pos2(right, rect.bottom()),
    ))
}

/// Reading-order position before a widget in a wrapped text flow: a previous
/// line is before it; on the same line only an x at or left of its left edge is.
fn before_row(pos: Pos2, rect: Rect) -> bool {
    pos.y < rect.top() || (pos.y <= rect.bottom() && pos.x <= rect.left())
}

/// Counterpart of [`before_row`]: later line, or same line at/after the right edge.
fn after_row(pos: Pos2, rect: Rect) -> bool {
    pos.y > rect.bottom() || (pos.y >= rect.top() && pos.x >= rect.right())
}

/// Lays out invisible text for [`overlay_galley`].
pub(crate) fn transparent_galley(ui: &Ui, text: &str, font_id: FontId) -> Arc<Galley> {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font_id, Color32::TRANSPARENT)
}
