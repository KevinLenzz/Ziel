use super::*;

impl Harness {
    pub(crate) fn more_screen(&mut self, ui: &mut egui::Ui, art: &Art<'_>, bounds: egui::Rect) {
        let body = egui::Rect::from_min_max(
            bounds.min + egui::vec2(14. * art.scale, 0.),
            bounds.max - egui::vec2(14. * art.scale, 8. * art.scale),
        );
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("more-view").max_rect(body),
            |ui| {
                ui.set_clip_rect(body);
                roomy_style(ui.style_mut(), art.scale);
                let lang = self.book.language;
                ui.add_space(48. * art.scale);
                ui.horizontal(|ui| {
                    if art
                        .flow_button(
                            ui,
                            "more-back",
                            "arrow-left",
                            24.,
                            i18n::t(lang, Key::BackToChat),
                        )
                        .clicked()
                    {
                        self.controls.show_more = false;
                        ui.ctx().request_repaint();
                    }
                    ui.heading(i18n::t(lang, Key::More));
                });
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::Language));
                    ui.selectable_value(&mut self.book.language, Lang::Zh, "中文");
                    ui.selectable_value(&mut self.book.language, Lang::En, "English");
                });
                if self.book.language != lang {
                    self.persist_sessions();
                }
                ui.horizontal_top(|ui| {
                    ui.label(i18n::t(lang, Key::Theme));
                    ui.add_space(8. * art.scale);
                    // Keep the picker one row high and scroll sideways. Six full
                    // cards would otherwise wrap differently at every window size
                    // and push the settings categories below the viewport. Cap the
                    // viewport to the body so cards cannot paint past the content
                    // margin, and leave trailing padding when scrolled to the end.
                    let width = (ui.available_width() - 8. * art.scale).max(0.);
                    let scrolled = egui::ScrollArea::horizontal()
                        .id_salt("theme-cards")
                        .max_width(width)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for kind in crate::theme::ThemeKind::all() {
                                    let selected = self.book.theme == kind;
                                    let card = theme_card(ui, art, kind, selected);
                                    if card.clicked() && !selected {
                                        self.apply_theme(ui.ctx(), art, kind);
                                    }
                                }
                                ui.add_space(8. * art.scale);
                            });
                        });
                    if scrolled.content_size.x > scrolled.inner_rect.width() + 1. {
                        // The themed scrollbars are intentionally invisible, so a
                        // hard cut would look like a layout bug. Fade the right edge
                        // to show that the carousel continues.
                        let fade = egui::Rect::from_min_max(
                            egui::pos2(
                                scrolled.inner_rect.right() - 18. * art.scale,
                                scrolled.inner_rect.top(),
                            ),
                            scrolled.inner_rect.right_bottom(),
                        );
                        let mut mesh = egui::Mesh::default();
                        mesh.colored_vertex(fade.left_top(), egui::Color32::TRANSPARENT);
                        mesh.colored_vertex(fade.right_top(), art.colors.paper);
                        mesh.colored_vertex(fade.right_bottom(), art.colors.paper);
                        mesh.colored_vertex(fade.left_bottom(), egui::Color32::TRANSPARENT);
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        ui.painter().add(egui::Shape::mesh(mesh));
                    }
                });
                let title = ui.label(i18n::t(lang, Key::ThemeToggleTitle));
                title.on_hover_text(i18n::t(lang, Key::ThemeToggleHint));
                let light_before = self.book.light_theme;
                let dark_before = self.book.dark_theme;
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::ThemeLight));
                    for kind in crate::theme::ThemeKind::light_options() {
                        ui.selectable_value(&mut self.book.light_theme, kind, kind.short_label());
                    }
                });
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::ThemeDark));
                    for kind in crate::theme::ThemeKind::dark_options() {
                        ui.selectable_value(&mut self.book.dark_theme, kind, kind.short_label());
                    }
                });
                let light_changed = self.book.light_theme != light_before;
                let dark_changed = self.book.dark_theme != dark_before;
                if light_changed || dark_changed {
                    // If the preference being edited is the mode currently on
                    // screen, show it immediately; otherwise only persist it for
                    // the next sidebar toggle.
                    if self.effective_dark() && dark_changed {
                        self.apply_theme(ui.ctx(), art, self.book.dark_theme);
                    } else if !self.effective_dark() && light_changed {
                        self.apply_theme(ui.ctx(), art, self.book.light_theme);
                    } else {
                        self.persist_sessions();
                    }
                }
                let row_height = button_row_height(ui);
                labeled_row(ui, row_height, |ui| {
                    ui.label(i18n::t(lang, Key::FontSize));
                    for (key, size) in [
                        (Key::FontSizeSmall, crate::theme::MIN_UI_FONT_SIZE),
                        (Key::FontSizeStandard, crate::theme::DEFAULT_UI_FONT_SIZE),
                        (Key::FontSizeLarge, 18.),
                        (Key::FontSizeExtraLarge, crate::theme::MAX_UI_FONT_SIZE),
                    ] {
                        if ui
                            .selectable_label(
                                (self.book.font_size - size).abs() < 0.25,
                                i18n::t(lang, key),
                            )
                            .clicked()
                        {
                            self.book.font_size = size;
                            crate::theme::apply_ui_font_size(ui.ctx(), size);
                            // Re-promote the visible session so its formulas warm
                            // at the new body size instead of waiting for the next idle pass.
                            self.warmed_thread = None;
                            self.persist_sessions();
                            ui.ctx().request_repaint();
                        }
                    }
                });
                ui.separator();
                // Settings-window layout: a category rail on the left, the
                // selected page on the right. Keeps every tab reachable without
                // a horizontally growing strip as categories are added.
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(132. * art.scale);
                        ui.set_max_width(132. * art.scale);
                        // The categories do not fit in a short window; keep
                        // the rail independently scrollable so every tab stays
                        // reachable without scrolling the page content.
                        egui::ScrollArea::vertical()
                            .id_salt("more-nav-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (tab, title) in [
                                    (Tab::Memory, i18n::t(lang, Key::TabMemory)),
                                    (Tab::Models, i18n::t(lang, Key::TabModels)),
                                    (Tab::Code, i18n::t(lang, Key::TabCode)),
                                    (Tab::Editor, i18n::t(lang, Key::TabEditor)),
                                    (Tab::Web, i18n::t(lang, Key::TabWeb)),
                                    (Tab::Voice, i18n::t(lang, Key::TabVoice)),
                                    (Tab::Images, i18n::t(lang, Key::TabImages)),
                                    (Tab::Docs, i18n::t(lang, Key::TabDocs)),
                                    (Tab::Mcp, i18n::t(lang, Key::TabMcp)),
                                    (Tab::Desktop, i18n::t(lang, Key::TabDesktop)),
                                    (Tab::FileTree, i18n::t(lang, Key::TabFileTree)),
                                    (Tab::Archive, i18n::t(lang, Key::TabArchive)),
                                    (Tab::Shortcuts, i18n::t(lang, Key::TabShortcuts)),
                                    (Tab::Prompts, i18n::t(lang, Key::TabPrompts)),
                                    (Tab::Skills, i18n::t(lang, Key::TabSkills)),
                                    (Tab::Orchestration, i18n::t(lang, Key::TabOrchestration)),
                                    (Tab::Config, i18n::t(lang, Key::TabConfig)),
                                ] {
                                    ui.selectable_value(&mut self.controls.tab, tab, title);
                                }
                            });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("more-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                crate::widgets::settings_page(ui, art.scale, |ui| {
                                    match self.controls.tab {
                                        Tab::Memory => self.memory_tab(ui),
                                        Tab::Models => self.models_tab(ui, art.scale),
                                        Tab::Code => self.code_tab(ui, art),
                                        Tab::Editor => self.editor_tab(ui),
                                        Tab::Web => self.web_tab(ui),
                                        Tab::Voice => self.voice_tab(ui),
                                        Tab::Images => self.images_tab(ui, art.scale),
                                        Tab::Docs => self.docs_tab(ui, art.scale),
                                        Tab::Mcp => self.mcp_tab(ui, art.scale),
                                        Tab::Desktop => self.desktop_tab(ui, art.scale),
                                        Tab::FileTree => self.files_tab(ui),
                                        Tab::Archive => self.archive_tab(ui),
                                        Tab::Shortcuts => self.shortcuts_tab(ui, art.scale),
                                        Tab::Prompts => self.show_prompt_settings(ui, art),
                                        Tab::Skills => self.skills_tab(ui, art.scale),
                                        Tab::Orchestration => self.orchestration_tab(ui, art.scale),
                                        Tab::Config => self.config_tab(ui, art.scale),
                                    }
                                })
                            });
                    });
                });
            },
        );
    }
}

mod config;
mod preferences;
mod providers;
