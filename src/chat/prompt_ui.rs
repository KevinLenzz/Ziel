//! User-only editor for built-in prompt overrides on native and Web. Each dock
//! tab holds a draft and its last applied baseline in memory, independent of
//! the full TOML editor. Only an explicit save delegates to the configuration
//! transaction, which also checks for changes not yet applied to the Book.

use std::path::Path;

use eframe::egui;

use crate::{
    Art, Harness, Notice, PaneContent,
    editor::{self, EditorDoc, EditorPaint},
    i18n::{self, Key},
    prompts::Prompt,
    roomy_style,
    widgets::{labeled_row_with_column, widest_label},
};

impl Harness {
    pub(crate) fn show_prompt_settings(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let lang = self.book.language;
        let selected = ui
            .scope(|ui| {
                roomy_style(ui.style_mut(), art.scale);
                ui.heading(i18n::t(lang, Key::TabPrompts));
                ui.weak(i18n::t(lang, Key::PromptEditorSettingsHint));
                // One column for every prompt title, so the edit buttons line
                // up instead of following each title's length.
                let column = widest_label(ui, Prompt::ALL.iter().map(|prompt| prompt.title(lang)))
                    + ui.spacing().item_spacing.x;
                let mut selected = None;
                for &prompt in Prompt::ALL {
                    let edit = ui
                        .push_id(prompt.id(), |ui| {
                            labeled_row_with_column(ui, prompt.title(lang), column, |ui, _| {
                                ui.button(i18n::t(lang, Key::PromptEditorEdit))
                            })
                        })
                        .inner;
                    if edit.clicked() {
                        selected = Some(prompt);
                    }
                }
                selected
            })
            .inner;
        if let Some(prompt) = selected {
            self.open_prompt_editor(prompt);
            ui.ctx().request_repaint();
        }
    }

    pub(crate) fn open_prompt_editor(&mut self, prompt: Prompt) {
        self.request_view(PaneContent::PromptEditor(prompt));
    }

    pub(crate) fn release_prompt_editor(&mut self, prompt: Prompt) {
        self.prompt_docs.remove(&prompt);
        if self.focus_prompt_editor == Some(prompt) {
            self.focus_prompt_editor = None;
        }
    }

    pub(crate) fn paint_prompt_editor(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        bounds: egui::Rect,
        tab_id: u64,
        prompt: Prompt,
    ) {
        let lang = self.book.language;
        // Virtual path for the shared editor's display and language detection;
        // the tab ID scopes its widget state (including undo) to this opening.
        let name = format!("{}.txt", prompt.id());
        let path = Path::new(&name);
        let saved = self.book.prompts.get(prompt);
        let doc = self
            .prompt_docs
            .entry(prompt)
            .or_insert_with(|| EditorDoc::new(path, saved.to_owned()));
        let stale = sync_baseline(doc, saved);
        let focus = self.focus_prompt_editor == Some(prompt);
        if focus {
            self.focus_prompt_editor = None;
        }

        let save = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("prompt-editor", tab_id))
                    .max_rect(bounds),
                |ui| {
                    ui.shrink_clip_rect(bounds);
                    ui.painter().rect_filled(bounds, 0, art.colors.paper);
                    roomy_style(ui.style_mut(), art.scale);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                        .show(ui, |ui| {
                            if stale {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    i18n::t(lang, Key::PromptEditorConflict),
                                );
                                if ui.button(i18n::t(lang, Key::PromptEditorReload)).clicked() {
                                    doc.replace_text(saved);
                                    doc.mark_saved();
                                }
                            } else if ui
                                .add_enabled(
                                    doc.text != prompt.default_text(),
                                    egui::Button::new(i18n::t(lang, Key::PromptEditorResetDraft)),
                                )
                                .on_hover_text(i18n::t(lang, Key::PromptEditorResetHint))
                                .clicked()
                            {
                                doc.replace_text(prompt.default_text());
                            }
                            if focus {
                                editor::request_focus(ui, path);
                            }
                            editor::show(
                                ui,
                                art,
                                lang,
                                path,
                                doc,
                                EditorPaint {
                                    highlighter: &self.code,
                                    theme: self.book.code_theme,
                                    font_size: self.book.font_size,
                                    wrap: self.book.editor_wrap,
                                },
                            )
                        })
                        .inner
                },
            )
            .inner;
        if save {
            self.save_prompt_editor(prompt);
            ui.ctx().request_repaint();
        }
    }

    fn save_prompt_editor(&mut self, prompt: Prompt) {
        // Move the buffer out during the transaction so both the draft and
        // baseline can be passed without cloning. Reinsert even on failure.
        let Some(mut doc) = self.prompt_docs.remove(&prompt) else {
            return;
        };
        let lang = self.book.language;
        if doc.is_dirty() {
            self.status = if doc.saved_text() != self.book.prompts.get(prompt) {
                Notice::Error(i18n::t(lang, Key::PromptEditorConflict).into())
            } else {
                match self.save_prompt(prompt, doc.saved_text(), &doc.text) {
                    Ok(()) => {
                        let saved = self.book.prompts.get(prompt);
                        if doc.text != saved {
                            doc.replace_text(saved);
                        }
                        doc.mark_saved();
                        i18n::t(lang, Key::PromptEditorSaved).into()
                    }
                    Err(error) => Notice::Error(
                        format!("{}: {error}", i18n::t(lang, Key::PromptEditorSaveFailed)).into(),
                    ),
                }
            };
        }
        self.prompt_docs.insert(prompt, doc);
    }
}

/// Follow applied config changes while clean, but never adopt a different
/// baseline beneath a dirty draft. An identical applied value is already saved.
fn sync_baseline(doc: &mut EditorDoc, current: &str) -> bool {
    if doc.saved_text() == current {
        return false;
    }
    if doc.text != current {
        if doc.is_dirty() {
            return true;
        }
        doc.replace_text(current);
    }
    doc.mark_saved();
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        bounds: egui::Rect,
        events: Vec<egui::Event>,
        draw: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            draw,
        );
        output.textures_delta.clear();
        output
    }

    fn text_shape<'a>(output: &'a egui::FullOutput, label: &str) -> &'a egui::epaint::TextShape {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label {label:?}"))
    }

    fn click(pos: egui::Pos2, mut draw: impl FnMut(Vec<egui::Event>)) {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![egui::Event::PointerMoved(pos), press(true)]);
        draw(vec![press(false)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn settings_edit_button_opens_a_split_and_focuses_the_editor() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let prompt = Prompt::ALL[0];
        let lang = app.book.language;
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960., 1100.));
        let textures = crate::load_art(&ctx, false);
        let mut art = Art {
            origin: bounds.min,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let edit = i18n::t(lang, Key::PromptEditorEdit);
        let expected_size = crate::theme::Typography::default().body * app.font_scale();
        app.controls.show_more = true;
        for scale in [0.8, 1.2] {
            art.scale = scale;
            let output = frame(&ctx, bounds, vec![], |ui| {
                app.show_prompt_settings(ui, &art);
            });
            let first = text_shape(&output, prompt.title(lang));
            let button = text_shape(&output, edit);
            // Compare the line boxes, not the ink bounds: fallback CJK
            // glyphs can have different ascenders on Linux and in Chrome.
            let center_y =
                |text: &egui::epaint::TextShape| text.pos.y + text.galley.rect.center().y;
            let (label_y, button_y) = (center_y(first), center_y(button));
            assert!(
                (label_y - button_y).abs() <= 1.,
                "prompt title and edit button share a center axis: {label_y} vs {button_y}"
            );
            assert_eq!(
                button.galley.job.sections[0].format.font_id.size,
                expected_size
            );
            // Later entries live below the scroll viewport in short windows.
            text_shape(&output, Prompt::ALL[1].title(lang));
        }

        let settings = |app: &mut Harness, events| {
            frame(&ctx, bounds, events, |ui| {
                app.show_prompt_settings(ui, &art)
            })
        };
        let output = settings(&mut app, vec![]);
        click(
            text_shape(&output, edit).visual_bounding_rect().center(),
            |events| {
                settings(&mut app, events);
            },
        );
        assert!(!app.controls.show_more);
        let content = PaneContent::PromptEditor(prompt);
        assert_eq!(app.pending_view.as_ref(), Some(&content));

        let render = |app: &mut Harness, events| {
            frame(&ctx, bounds, events, |ui| app.paint_panes(ui, &art, bounds))
        };
        render(&mut app, vec![]);
        let output = render(&mut app, vec![]);
        text_shape(&output, prompt.title(lang));
        let id = app.panes.find_view(&content).unwrap();
        assert_eq!(app.panes.layout().len(), 2);
        assert_eq!(app.panes.focused_id(), Some(id));
        render(&mut app, vec![egui::Event::Text("focus probe".into())]);
        assert!(app.prompt_docs[&prompt].text.contains("focus probe"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn narrow_tab_reuses_draft_blocks_stale_save_and_releases_on_close() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let prompt = Prompt::ALL[0];
        let lang = app.book.language;
        let original = app.book.prompts.get(prompt).to_owned();
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 320.));
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: bounds.min,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let render = |app: &mut Harness, events| {
            frame(&ctx, bounds, events, |ui| app.paint_panes(ui, &art, bounds))
        };
        let content = PaneContent::PromptEditor(prompt);
        app.open_prompt_editor(prompt);
        render(&mut app, vec![]);
        render(&mut app, vec![]);
        let id = app.panes.find_view(&content).unwrap();
        let draft = format!("{original}\nLocal draft.");
        app.prompt_docs
            .get_mut(&prompt)
            .unwrap()
            .replace_text(&draft);
        assert_eq!(app.panes.layout().len(), 1);
        assert!(app.panes.focus(1));
        app.controls.show_more = true;
        app.open_prompt_editor(prompt);
        assert!(!app.controls.show_more);
        render(&mut app, vec![]);
        render(&mut app, vec![]);
        assert_eq!(app.panes.tab_count(), 2);
        assert_eq!(app.panes.focused_id(), Some(id));
        assert_eq!(app.prompt_docs[&prompt].text, draft);

        let external = format!("{original}\nConfig edit.");
        app.save_prompt(prompt, &original, &external).unwrap();
        let output = render(&mut app, vec![]);
        text_shape(&output, i18n::t(lang, Key::PromptEditorConflict));
        app.save_prompt_editor(prompt);
        assert!(matches!(app.status, Notice::Error(_)));
        assert_eq!(app.book.prompts.get(prompt), external);
        assert_eq!(app.prompt_docs[&prompt].text, draft);
        let reload = text_shape(&output, i18n::t(lang, Key::PromptEditorReload));
        click(reload.visual_bounding_rect().center(), |events| {
            render(&mut app, events);
        });
        assert_eq!(app.prompt_docs[&prompt].text, external);
        assert!(!app.prompt_docs[&prompt].is_dirty());

        let output = render(&mut app, vec![]);
        let reset = text_shape(&output, i18n::t(lang, Key::PromptEditorResetDraft));
        click(reset.visual_bounding_rect().center(), |events| {
            render(&mut app, events);
        });
        assert_eq!(
            app.book.prompts.get(prompt),
            external,
            "reset only stages a draft"
        );
        assert_eq!(app.prompt_docs[&prompt].text, prompt.default_text());
        let output = render(&mut app, vec![]);
        let save = text_shape(&output, i18n::t(lang, Key::EditorSave));
        click(save.visual_bounding_rect().center(), |events| {
            render(&mut app, events);
        });
        assert_eq!(app.book.prompts.get(prompt), prompt.default_text());
        assert!(!app.prompt_docs[&prompt].is_dirty());

        app.prompt_docs
            .get_mut(&prompt)
            .unwrap()
            .replace_text(&draft);
        app.handle_shortcuts(vec![crate::Shortcut::ClosePane], &ctx);
        assert!(!app.prompt_docs.contains_key(&prompt));
        assert!(app.panes.find_view(&content).is_none());
        app.open_prompt_editor(prompt);
        render(&mut app, vec![]);
        render(&mut app, vec![]);
        assert_eq!(app.prompt_docs[&prompt].text, prompt.default_text());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn clean_prompt_buffers_follow_config_without_replacing_dirty_drafts() {
        let mut doc = EditorDoc::new(Path::new("prompt.txt"), "original".into());
        assert!(!sync_baseline(&mut doc, "current"));
        assert_eq!(doc.text, "current");
        doc.replace_text("draft");
        assert!(sync_baseline(&mut doc, "different"));
        assert_eq!(doc.saved_text(), "current");
        assert_eq!(doc.text, "draft");
        assert!(!sync_baseline(&mut doc, "draft"));
        assert!(!doc.is_dirty());
    }
}
