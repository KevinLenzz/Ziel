//! Shared dock editor for Book-backed Rhai adapters. A provider ID is local to
//! its category, and the editor buffer is keyed by both. Neither target reads
//! or writes a script file: the .rhai path is a display name and lexer hint.

use std::path::Path;

use eframe::egui;

use crate::{
    Art, Harness, Notice, PaneContent, editor,
    i18n::{self, Key},
    roomy_style,
    sessions::Book,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AdapterScript {
    Web(u64),
    Voice(u64),
    Image(u64),
    Document(u64),
}

impl AdapterScript {
    pub(crate) fn source(self, book: &Book) -> Option<(&str, &str)> {
        macro_rules! source {
            ($providers:ident, $id:ident) => {{
                let provider = book.$providers.iter().find(|p| p.id == $id)?;
                (provider.name.as_str(), provider.script.as_str())
            }};
        }
        Some(match self {
            Self::Web(id) => source!(web_providers, id),
            Self::Voice(id) => source!(voice_providers, id),
            Self::Image(id) => source!(image_providers, id),
            Self::Document(id) => source!(doc_providers, id),
        })
    }

    pub(crate) fn title(self, book: &Book) -> Option<String> {
        let (name, _) = self.source(book)?;
        Some(script_name(name))
    }

    fn script_mut(self, book: &mut Book) -> Option<&mut String> {
        Some(match self {
            Self::Web(id) => &mut book.web_providers.iter_mut().find(|p| p.id == id)?.script,
            Self::Voice(id) => &mut book.voice_providers.iter_mut().find(|p| p.id == id)?.script,
            Self::Image(id) => &mut book.image_providers.iter_mut().find(|p| p.id == id)?.script,
            Self::Document(id) => &mut book.doc_providers.iter_mut().find(|p| p.id == id)?.script,
        })
    }

    fn validate(self, book: &Book, text: &str) -> Result<(), String> {
        match self {
            Self::Web(id) => {
                let Some(provider) = book.web_providers.iter().find(|p| p.id == id) else {
                    return Err(i18n::t(book.language, Key::AdapterProviderMissing).into());
                };
                crate::websearch::validate_adapter(text, provider.kind)
            }
            Self::Voice(_) => crate::voice::validate_adapter(text),
            Self::Image(_) => crate::vision::validate_adapter(text),
            Self::Document(_) => crate::documents::validate_adapter(text),
        }
    }
}

fn script_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
        .collect();
    format!("{safe}.rhai")
}

impl Harness {
    pub(crate) fn open_adapter_script(&mut self, script: AdapterScript) {
        self.request_view(PaneContent::AdapterScript(script));
    }

    /// Called when a provider is deleted from More. Its ID can be reused, so
    /// neither a tab nor an old unsaved buffer may survive that deletion.
    pub(crate) fn discard_adapter_script(&mut self, script: AdapterScript) {
        let content = PaneContent::AdapterScript(script);
        if self.pending_view.as_ref() == Some(&content) {
            self.pending_view = None;
        }
        self.panes.close_view(&content);
        self.script_docs.remove(&script);
    }

    pub(crate) fn paint_adapter_script(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        bounds: egui::Rect,
        script: AdapterScript,
    ) {
        let lang = self.book.language;
        let Some((name, saved)) = script.source(&self.book) else {
            ui.weak(i18n::t(lang, Key::AdapterProviderMissing));
            return;
        };
        let title = script_name(name);
        let path = Path::new(&title);
        let doc = self
            .script_docs
            .entry(script)
            .or_insert_with(|| editor::EditorDoc::new(path, saved.to_owned()));
        let save = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("adapter-script", script))
                    .max_rect(bounds),
                |ui| {
                    ui.shrink_clip_rect(bounds);
                    ui.painter().rect_filled(bounds, 0, art.colors.paper);
                    roomy_style(ui.style_mut(), art.scale);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                        .show(ui, |ui| {
                            editor::show(
                                ui,
                                art,
                                lang,
                                path,
                                doc,
                                editor::EditorPaint {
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
            self.save_adapter_script(script);
        }
    }

    /// Validate before updating the provider. If persistence fails, restore the
    /// live script and leave the user's editor buffer dirty for a retry.
    fn save_adapter_script(&mut self, script: AdapterScript) {
        let Some(doc) = self.script_docs.get_mut(&script) else {
            return;
        };
        let lang = self.book.language;
        if let Err(error) = script.validate(&self.book, &doc.text) {
            self.status =
                Notice::Error(format!("{}: {error}", i18n::t(lang, Key::ScriptInvalid)).into());
            return;
        }
        let Some(slot) = script.script_mut(&mut self.book) else {
            self.status = Notice::Error(i18n::t(lang, Key::AdapterProviderMissing).into());
            return;
        };
        let previous = std::mem::replace(slot, doc.text.clone());
        match self.book.save(&mut *self.store) {
            Ok(()) => {
                doc.mark_saved();
                self.status = i18n::t(lang, Key::ScriptSaved).into();
            }
            Err(error) => {
                if let Some(slot) = script.script_mut(&mut self.book) {
                    *slot = previous;
                }
                self.status = Notice::Error(
                    format!("{}: {error}", i18n::t(lang, Key::EditorSaveFailed)).into(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::CodeRole;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn adapter_editor_keeps_highlighted_drafts_and_validates_before_save() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let script = AdapterScript::Image(app.book.image_providers[0].id);

        app.book.voice_providers[0].id = app.book.image_providers[0].id;
        let voice = AdapterScript::Voice(app.book.image_providers[0].id);
        let original = script
            .source(&app.book)
            .expect("image adapter")
            .1
            .to_owned();
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 320.));
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: bounds.min,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let render = |app: &mut Harness| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| app.paint_panes(ui, &art, bounds),
            );
            output.textures_delta.clear();
            output
        };
        app.controls.show_more = true;
        app.open_adapter_script(script);
        assert!(!app.controls.show_more);
        render(&mut app);
        let output = render(&mut app);
        let galley = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().contains("fn request") => {
                    Some(&text.galley)
                }
                _ => None,
            })
            .expect("narrow-layout fallback selects the editor tab");
        let keyword = app.book.code_theme.color(CodeRole::Keyword);
        assert!(
            galley
                .job
                .sections
                .iter()
                .any(|section| section.format.color == keyword)
        );

        let invalid = "fn request(ctx) { #{} }\nfn parse(ctx, response) { \"\" }";
        app.script_docs.get_mut(&script).unwrap().text = invalid.into();
        app.save_adapter_script(script);
        assert!(matches!(app.status, Notice::Error(_)));
        assert!(app.script_docs[&script].is_dirty());
        assert_eq!(script.source(&app.book).unwrap().1, original);
        let reloaded = Book::load(&*app.store).unwrap().unwrap();
        assert_eq!(script.source(&reloaded).unwrap().1, original);

        app.open_adapter_script(voice);
        render(&mut app);
        render(&mut app);
        assert!(app.script_docs[&voice].text.contains("multipart"));
        app.open_adapter_script(script);
        render(&mut app);
        render(&mut app);
        assert_eq!(app.panes.tab_count(), 3);
        assert_eq!(app.script_docs[&script].text, invalid);
        assert_eq!(
            app.panes
                .focused_id()
                .and_then(|id| app.panes.content_of(id)),
            Some(PaneContent::AdapterScript(script))
        );

        let valid = format!("{original}\n// saved");
        app.script_docs.get_mut(&script).unwrap().text = valid.clone();
        app.save_adapter_script(script);
        assert!(!app.script_docs[&script].is_dirty());
        let reloaded = Book::load(&*app.store).unwrap().unwrap();
        assert_eq!(script.source(&reloaded).unwrap().1, valid);

        app.handle_shortcuts(vec![crate::Shortcut::ClosePane], &ctx);
        assert!(!app.script_docs.contains_key(&script));
        assert_eq!(app.panes.tab_count(), 2);
        app.discard_adapter_script(voice);
        assert!(!app.script_docs.contains_key(&voice));
        assert_eq!(app.panes.tab_count(), 1);
    }
}
