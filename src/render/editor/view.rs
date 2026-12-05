use super::*;

/// Give the text field keyboard focus when activating a tab programmatically.
/// Call from the same UI scope as [`show`], before drawing the field.
pub(crate) fn request_focus(ui: &Ui, path: &Path) {
    let id = editor_text_id(ui, path);
    ui.memory_mut(|memory| memory.request_focus(id));
}

fn editor_text_id(ui: &Ui, path: &Path) -> egui::Id {
    ui.make_persistent_id(("editor-text", path))
}

/// Renders the editor. Returns `true` when the user asked to save (button or
/// Ctrl+S); the caller owns persistence and reporting errors.
pub(crate) fn show(
    ui: &mut Ui,
    art: &Art<'_>,
    lang: Lang,
    path: &Path,
    doc: &mut EditorDoc,
    paint: EditorPaint<'_>,
) -> bool {
    let mut save_requested = false;
    let title = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("text")
        .to_owned();
    ui.horizontal(|ui| {
        // Keep the save button on the right edge at every pane width: the title
        // gets what remains and truncates instead of pushing the controls out.

        let row_height = ui.spacing().interact_size.y;
        let reserved = 150. * art.scale;
        let title_width = (ui.available_width() - reserved).max(1.);
        ui.add_sized(
            [title_width, row_height],
            egui::Label::new(
                RichText::new(title.clone()).font(egui::TextStyle::Heading.resolve(ui.style())),
            )
            .truncate(),
        );
        if doc.is_dirty() {
            ui.label(RichText::new("●").color(art.colors.muted))
                .on_hover_text(i18n::t(lang, I18nKey::EditorUnsaved));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(i18n::t(lang, I18nKey::EditorSave))
                .on_hover_text(i18n::t(lang, I18nKey::EditorSaveHint))
                .clicked()
            {
                save_requested = true;
            }
            ui.weak(doc.language_label.clone());
        });
    });
    // The path gets its own row so a narrow pane cannot clip it or the save
    // controls; it truncates at the pane edge like the title does.
    ui.add(
        egui::Label::new(RichText::new(path.display().to_string()).color(art.colors.muted))
            .truncate(),
    );
    ui.separator();
    let text_id = editor_text_id(ui, path);
    // An unrelated editor pane must not consume the focused editor's shortcut.
    if ui.memory(|mem| mem.has_focus(text_id))
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::S))
    {
        save_requested = true;
    }

    let font = FontId::monospace(paint.font_size);
    let line_count = doc.text.lines().count().max(1) + usize::from(doc.text.ends_with('\n'));
    // Prefer-line mode needs the widest logical line so the ScrollArea can
    // scroll horizontally. Wrapped mode uses the available width instead.
    let longest_line = doc
        .text
        .lines()
        .max_by_key(|line| line.chars().count())
        .unwrap_or("");
    let content_width = ui
        .painter()
        .layout_no_wrap(
            longest_line.to_owned(),
            font.clone(),
            egui::Color32::TRANSPARENT,
        )
        .size()
        .x;
    // Reserve a gutter wide enough for the largest line number.
    let gutter_width = ui
        .painter()
        .layout_no_wrap(
            "0".repeat(line_count.to_string().len()),
            font.clone(),
            egui::Color32::TRANSPARENT,
        )
        .size()
        .x
        + 18.;
    let language = doc.language.clone();
    let scroll_id = ui.make_persistent_id(("editor-scroll", path));

    // Completion keys must be consumed before TextEdit sees them, otherwise
    // Enter adds a newline and Tab moves focus.
    let mut accept = None;
    if doc.completion.open {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            doc.completion.open = false;
            doc.completion.suppressed = Some(doc.completion.prefix.clone());
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            doc.completion.selected =
                (doc.completion.selected + 1) % doc.completion.candidates.len().max(1);
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowUp)) {
            let len = doc.completion.candidates.len().max(1);
            doc.completion.selected = (doc.completion.selected + len - 1) % len;
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab))
            || ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
        {
            accept = Some(doc.completion.selected);
        }
    }

    let mut cursor_rect = None;
    let mut cursor_index = 0;
    // Wrapped text must not keep a horizontal scroll region: its width is the
    // pane viewport, so narrowing the pane rewraps instead of scrolling sideways.
    if paint.wrap == SoftWrap::PreferLine {
        // Floating bars stay at opacity 0 until hover, so a clipped line looks
        // like it cannot scroll. A solid bar reserves its lane and stays visible.
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
    }
    let scroll = match paint.wrap {
        SoftWrap::Wrap => ScrollArea::vertical(),
        SoftWrap::PreferLine => ScrollArea::both(),
    };
    scroll
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let viewport = ui.available_rect_before_wrap();
            let text_width = (viewport.width() - gutter_width).max(1.);
            // The gutter and TextEdit share this viewport's top. A spacer in
            // the vertical layout advances y, not x, so reserve the gutter by
            // offsetting the editor's own bounds instead.
            let text_origin = viewport.min + egui::vec2(gutter_width, 0.);
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                let text = text.as_str();
                let highlight = paint
                    .highlighter
                    .highlight(language.as_deref().unwrap_or("text"), text);
                let max_width = match paint.wrap {
                    SoftWrap::Wrap => wrap_width.max(1.),
                    SoftWrap::PreferLine => f32::INFINITY,
                };
                let job = code_block::layout_job(
                    text,
                    &highlight.spans,
                    paint.theme,
                    font.clone(),
                    max_width,
                );
                ui.painter().layout_job(job)
            };
            let desired_width = match paint.wrap {
                // No floor above the pane: a floor overflows a narrow pane
                // instead of wrapping.
                SoftWrap::Wrap => text_width,
                SoftWrap::PreferLine => content_width.max(text_width),
            };
            let output = ui
                .scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        text_origin,
                        egui::vec2(desired_width, viewport.height()),
                    )),
                    |ui| {
                        TextEdit::multiline(&mut doc.text)
                            .id(text_id)
                            .code_editor()
                            .desired_rows(line_count.max(12))
                            .desired_width(desired_width)
                            .layouter(&mut layouter)
                            .show(ui)
                    },
                )
                .inner;
            output
                .response
                .ctx
                .accesskit_node_builder(output.response.id, |node| {
                    node.set_label(title.clone());
                });
            crate::clipboard::edit_menu(&output.response, art.scale);
            // Numbers come from the laid-out galley: wrapped continuations
            // get no number, so the gutter always marks real logical lines.
            paint_line_numbers(
                ui,
                text_origin.x - 6.,
                output.galley_pos.y,
                &output.galley,
                &font,
                art.colors.muted,
            );
            let edited = output.response.changed();
            if let Some(range) = output.cursor_range {
                cursor_index = range.primary.index.0;
                let cursor = eframe::egui::text::CCursor::new(cursor_index);
                let local = output.galley.pos_from_cursor(cursor);
                cursor_rect = Some(local.translate(output.galley_pos.to_vec2()));
            }
            if let Some(index) = accept {
                let candidate = doc.completion.candidates.get(index).cloned();
                if let Some(candidate) = candidate {
                    let completion = std::mem::take(&mut doc.completion);
                    let new_index = doc.replace_prefix(&completion, &candidate);
                    let mut state = output.state;
                    state
                        .cursor
                        .set_char_range(Some(egui::text_selection::CCursorRange::one(
                            eframe::egui::text::CCursor::new(new_index),
                        )));
                    state.store(ui.ctx(), text_id);
                }
            } else if output.response.has_focus() {
                if edited {
                    doc.refresh_completion(cursor_index, true, language.as_deref());
                } else if doc.completion.open && doc.completion.cursor != cursor_index {
                    // A click or caret move without typing must not keep (or
                    // reopen) the popup on the token under the pointer.
                    doc.dismiss_completion_on_cursor_move(cursor_index);
                }
            }
        });

    if doc.completion.open
        && !doc.completion.candidates.is_empty()
        && let Some(rect) = cursor_rect
    {
        let mut clicked = None;
        egui::Area::new(ui.make_persistent_id(("editor-completions", path)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.left_bottom() + egui::vec2(0., 4.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(160.);
                    for (index, candidate) in doc.completion.candidates.iter().enumerate() {
                        if ui
                            .selectable_label(index == doc.completion.selected, candidate)
                            .clicked()
                        {
                            clicked = Some(index);
                        }
                    }
                });
            });
        if let Some(index) = clicked
            && let Some(candidate) = doc.completion.candidates.get(index).cloned()
        {
            let completion = std::mem::take(&mut doc.completion);
            let new_index = doc.replace_prefix(&completion, &candidate);
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), text_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text_selection::CCursorRange::one(
                        eframe::egui::text::CCursor::new(new_index),
                    )));
                state.store(ui.ctx(), text_id);
            }
            ui.ctx().request_repaint();
        }
    }

    save_requested
}

/// One entry per logical line: its 1-based number and the y offset of its first
/// visual row relative to the galley. Wrapped continuations are skipped because
/// only a row following a `\n` starts a new logical line.
pub(crate) fn logical_line_starts(galley: &egui::Galley) -> Vec<(usize, f32)> {
    let mut lines = Vec::new();
    let mut line = 1;
    let mut at_start = true;
    for placed in &galley.rows {
        if at_start {
            lines.push((line, placed.pos.y));
            line += 1;
        }
        at_start = placed.ends_with_newline;
    }
    lines
}

/// Paints one number per logical line in the gutter. Wrapped continuation rows
/// belong to the line above and intentionally receive no number.
fn paint_line_numbers(
    ui: &Ui,
    right: f32,
    top: f32,
    galley: &egui::Galley,
    font: &FontId,
    color: egui::Color32,
) {
    let clip = ui.clip_rect();
    let line_height = galley.rows.first().map_or(font.size, |row| row.row.size.y);
    for (line, y) in logical_line_starts(galley) {
        let y = top + y;
        if y + line_height < clip.top() || y > clip.bottom() {
            continue;
        }
        ui.painter().text(
            egui::pos2(right, y),
            egui::Align2::RIGHT_TOP,
            line.to_string(),
            font.clone(),
            color,
        );
    }
}
