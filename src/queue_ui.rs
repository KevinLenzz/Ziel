//! Compact branch outbox above the composer. The surrounding panel supplies a
//! height budget so long queues never hide the text editor or grow the dock.
//! Rows are identified by their branch ID so the same queue can be drawn while
//! its branch is in the background.

use eframe::egui;

use crate::{
    Art, clipboard,
    i18n::{self, Key, Lang},
    message_queue::Queue,
};

pub(super) enum Action {
    Clear,
    Remove(u64),
    Edit(u64),
    Save,
    Cancel,
    Steer(u64),
    SendNow(u64),
}

pub(super) fn preferred_height(queue: &Queue, art: &Art<'_>) -> f32 {
    let font = crate::theme::Typography::default().body * art.font_scale;
    let header = font + 26. * art.scale;
    let row = font * 2. + 27. * art.scale;
    header
        + row * queue.len().min(3) as f32
        + if queue.edit.is_some() {
            58. * art.scale
        } else {
            0.
        }
}

/// The editor is drawn below the list instead of replacing a row, so the rows
/// after the edited one stay visible and the list keeps its stable order.
pub(super) fn show(
    ui: &mut egui::Ui,
    queue: &mut Queue,
    thread: u64,
    art: &Art<'_>,
    lang: Lang,
    height: f32,
) -> Option<Action> {
    let mut action = None;
    let paused = queue.paused;
    let steer = queue.steer;
    let font = crate::theme::Typography::default().body * art.font_scale;
    let header = font + 26. * art.scale;
    let editor_height = if queue.edit.is_some() {
        font * 2. + 40. * art.scale
    } else {
        0.
    };
    let list_height = (height - header - editor_height).max(font * 2.);
    ui.push_id(("queued-messages", thread), |ui| {
        ui.scope(|ui| {
            crate::roomy_style(ui.style_mut(), art.scale);
            let (messages, editor) = queue.ui_parts();
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "{} ({})",
                    i18n::t(lang, Key::QueuedMessages),
                    messages.len()
                ));
                if button(ui, lang, Key::QueueClearAll).clicked() {
                    action = Some(Action::Clear);
                }
                if paused {
                    ui.weak(i18n::t(lang, Key::QueuePaused));
                }
            });
            egui::ScrollArea::vertical()
                .id_salt(("queued-rows", thread))
                .max_height(list_height)
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    for row in messages.iter() {
                        let id = row.id;
                        let editing = editor.as_ref().is_some_and(|edit| edit.id == id);
                        ui.push_id(id, |ui| {
                            let preview = row.text.lines().next().unwrap_or_default();
                            if !preview.is_empty() {
                                // A dimmed preview keeps an edited row in place while
                                // its text lives in the editor below the list.
                                let text = egui::RichText::new(preview);
                                let text = if editing { text.weak() } else { text };
                                ui.add(egui::Label::new(text).truncate())
                                    .on_hover_text(&row.text);
                            }
                            if !row.files.is_empty() {
                                let names =
                                    row.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
                                ui.add(
                                    egui::Label::new(i18n::attachment_summary(lang, &names))
                                        .truncate(),
                                );
                            }
                            ui.horizontal_wrapped(|ui| {
                                if button(ui, lang, Key::Remove).clicked() {
                                    action = Some(Action::Remove(id));
                                }
                                if !editing {
                                    if ui
                                        .add_enabled(
                                            editor.is_none(),
                                            egui::Button::new(i18n::t(lang, Key::QueueEdit)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = Some(Action::Edit(id));
                                    }
                                    let selected = steer == Some(id);
                                    if ui
                                        .add(egui::Button::selectable(
                                            selected,
                                            i18n::t(lang, Key::QueueSteer),
                                        ))
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(i18n::t(lang, Key::QueueSteerHint))
                                        .clicked()
                                    {
                                        action = Some(Action::Steer(id));
                                    }
                                    if button(ui, lang, Key::QueueSendNow)
                                        .on_hover_text(i18n::t(lang, Key::QueueSendNowHint))
                                        .clicked()
                                    {
                                        action = Some(Action::SendNow(id));
                                    }
                                }
                            });
                        });
                        ui.separator();
                    }
                });
            if let Some(edit) = editor {
                ui.push_id(("queued-edit", edit.id), |ui| {
                    let input = ui.add(
                        egui::TextEdit::multiline(&mut edit.text)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                    let input = input.accessible_name(i18n::t(lang, Key::QueueEdit));
                    clipboard::edit_menu(&input, art.scale);
                    // Focus once, when the editor opens; a later frame must not
                    // steal focus back from the composer.
                    if edit.focus {
                        input.request_focus();
                        edit.focus = false;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, lang, Key::QueueSaveEdit).clicked() {
                            action = Some(Action::Save);
                        }
                        if button(ui, lang, Key::Cancel).clicked() {
                            action = Some(Action::Cancel);
                        }
                    });
                });
            }
        });
    });
    action
}

fn button(ui: &mut egui::Ui, lang: Lang, key: Key) -> egui::Response {
    ui.button(i18n::t(lang, key))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
