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
                                    (Tab::Desktop, i18n::t(lang, Key::TabDesktop)),
                                    (Tab::FileTree, i18n::t(lang, Key::TabFileTree)),
                                    (Tab::Archive, i18n::t(lang, Key::TabArchive)),
                                    (Tab::Shortcuts, i18n::t(lang, Key::TabShortcuts)),
                                    (Tab::Prompts, i18n::t(lang, Key::TabPrompts)),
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
                                        Tab::Desktop => self.desktop_tab(ui, art.scale),
                                        Tab::FileTree => self.files_tab(ui),
                                        Tab::Archive => self.archive_tab(ui),
                                        Tab::Shortcuts => self.shortcuts_tab(ui, art.scale),
                                        Tab::Prompts => self.show_prompt_settings(ui, art),
                                        Tab::Orchestration => self.orchestration_tab(ui),
                                        Tab::Config => self.config_tab(ui, art.scale),
                                    }
                                })
                            });
                    });
                });
            },
        );
    }

    /// Default expansion of newly opened Files trees. Explicit per-folder
    /// toggles live in `SessionControls::file_tree_states`; changing the default
    /// clears them so the new choice is visible immediately.
    pub(crate) fn files_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::FileTreeDefaultTitle));
        ui.label(i18n::t(lang, Key::FileTreeDefaultHint));
        let current = self.book.file_tree_default;
        let mut next = current;
        for (mode, key) in [
            (
                crate::file_tree::FileTreeDefault::Expanded,
                Key::FileTreeDefaultExpanded,
            ),
            (
                crate::file_tree::FileTreeDefault::Collapsed,
                Key::FileTreeDefaultCollapsed,
            ),
        ] {
            ui.selectable_value(&mut next, mode, i18n::t(lang, key));
        }
        if next != current {
            self.book.file_tree_default = next;
            self.controls.file_tree_states.clear();
            self.persist_sessions();
        }
    }

    /// Opt-in native `agent-desktop` CLI bridge. Off by default; the browser
    /// build shows a clear unavailable notice instead of pretending it can run
    /// local processes.
    pub(crate) fn desktop_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DesktopTitle));
        ui.label(i18n::t(lang, Key::DesktopHint));
        ui.add_space(6.);
        ui.label(
            egui::RichText::new(i18n::t(lang, Key::DesktopWarning))
                .color(ui.visuals().warn_fg_color),
        );
        ui.add_space(8.);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = scale;
            ui.weak(i18n::t(lang, Key::DesktopUnavailable));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut changed = false;
            let mut enabled = self.book.desktop.enabled;
            if ui
                .checkbox(&mut enabled, i18n::t(lang, Key::DesktopEnable))
                .changed()
            {
                self.book.desktop.enabled = enabled;
                changed = true;
            }
            let mut executable = self.book.desktop.executable.clone();
            crate::widgets::labeled_input(
                ui,
                i18n::t(lang, Key::DesktopExecutable),
                |ui, label_id| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut executable)
                            .desired_width(f32::INFINITY)
                            .hint_text(i18n::t(lang, Key::DesktopExecutableHint)),
                    );
                    let response = response.labelled_by(label_id);
                    crate::clipboard::edit_menu(&response, scale);
                },
            );
            if executable != self.book.desktop.executable {
                self.book.desktop.executable = executable;
                changed = true;
            }
            if changed {
                self.persist_sessions();
            }
            ui.add_space(6.);
            match crate::desktop::resolve(&self.book.desktop.executable) {
                Some(path) => {
                    ui.label(i18n::t(lang, Key::DesktopFound));
                    ui.weak(path.display().to_string());
                }
                None => {
                    ui.weak(i18n::t(lang, Key::DesktopNotFound));
                }
            }
        }
    }

    /// Applies a theme everywhere: app visuals, cached textures, formula and
    /// Mermaid colors. Kept in one place so the picker cards, the sidebar toggle
    /// and theme-preference rows share exactly the same behavior.
    pub(crate) fn apply_theme(
        &mut self,
        ctx: &egui::Context,
        art: &Art<'_>,
        kind: crate::theme::ThemeKind,
    ) {
        self.book.theme = kind;
        self.apply_theme_kind(ctx, kind, art.scale);
        self.persist_sessions();
        ctx.request_repaint();
    }

    /// Installs the palette without touching the file or the book. The config
    /// document already carries the new theme when this runs from a TOML apply.
    pub(crate) fn apply_theme_kind(
        &mut self,
        ctx: &egui::Context,
        kind: crate::theme::ThemeKind,
        scale: f32,
    ) {
        self.theme_kind = kind;
        self.textures.clear();
        let palette = kind.palette();
        self.math.retheme(palette.ink, ctx.pixels_per_point());
        self.mermaid.retheme(ctx, palette, scale);
        let visuals = crate::theme::app_visuals_for(kind);
        ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
        ctx.set_visuals_of(egui::Theme::Dark, visuals);
        ctx.set_theme(if kind.dark() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
    }

    /// The sidebar light/dark button uses the two themes configured in More,
    /// instead of always forcing the built-in default palette.
    pub(crate) fn toggle_light_dark(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        let target = if self.theme_kind.dark() {
            self.book.light_theme
        } else {
            self.book.dark_theme
        };
        self.apply_theme(ctx, art, target);
    }

    /// Image-recognition providers. The primary chat model is tried first; this
    /// list only runs when it cannot accept images.
    pub(crate) fn images_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::ImageProvidersTitle));
        ui.label(i18n::t(lang, Key::ImageProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
        }
        let mut active = self.book.active_image_provider;
        let effective = active.or_else(|| self.book.image_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.image_providers {
            ui.push_id(("image-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let actions = adapter_actions(ui, lang, AdapterScript::Image(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .image_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .image_providers
                .push(crate::vision::ImageProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            self.book
                .image_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Image(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::ImageGuide);
        }
        if changed {
            self.book.active_image_provider = active;
            self.persist_sessions();
        }
    }

    /// Custom document parsers. Provider-native file parsing and local
    /// extraction are tried first; this provider list is the last-resort parser.
    pub(crate) fn docs_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DocProvidersTitle));
        ui.label(i18n::t(lang, Key::DocProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
            ui.weak(i18n::t(lang, Key::JsWasmAvailable));
        } else {
            ui.weak(i18n::t(lang, Key::JsWasmOnly));
        }
        let mut active = self.book.active_doc_provider;
        let effective = active.or_else(|| self.book.doc_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.doc_providers {
            ui.push_id(("doc-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let extensions = ui.add(
                            egui::TextEdit::singleline(&mut provider.extensions)
                                .desired_width(180.)
                                .hint_text(i18n::t(lang, Key::DocExtensions)),
                        );
                        let extensions =
                            extensions.accessible_name(i18n::t(lang, Key::DocExtensions));
                        changed |= extensions.changed();
                        let actions =
                            adapter_actions(ui, lang, AdapterScript::Document(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .doc_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .doc_providers
                .push(crate::documents::DocProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            self.book.doc_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Document(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::DocGuide);
        }
        if changed {
            self.book.active_doc_provider = active;
            self.persist_sessions();
        }
    }

    pub(crate) fn web_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        // Finish a previous test before borrowing the provider list for editing.
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.web_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.web_test_result = Some((id, outcome));
            self.controls.web_test = None;
        }
        ui.heading(i18n::t(lang, Key::WebProvidersTitle));
        ui.label(i18n::t(lang, Key::WebProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::WebAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        let test_running = self.controls.web_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.web_test_result.clone();
        for (kind, title) in [
            (crate::websearch::WebKind::Search, Key::WebSearchTitle),
            (crate::websearch::WebKind::Fetch, Key::WebFetchTitle),
        ] {
            ui.heading(i18n::t(lang, title));
            if kind == crate::websearch::WebKind::Fetch {
                labeled_input(ui, i18n::t(lang, Key::WebTestUrl), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.controls.web_test_url)
                            .desired_width(360.),
                    );
                    field.labelled_by(label_id);
                });
                ui.weak(i18n::t(lang, Key::WebTestUrlHint));
            }
            for provider in self
                .book
                .web_providers
                .iter_mut()
                .filter(|provider| provider.kind == kind)
            {
                crate::widgets::settings_card(ui, |ui| {
                    labeled_row(ui, button_row_height(ui), |ui| {
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name).desired_width(180.),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        if ui.button(i18n::t(lang, Key::WebTest)).clicked() {
                            test_request = Some(provider.clone());
                        }
                        let actions = adapter_actions(ui, lang, AdapterScript::Web(provider.id));
                        open_script = open_script.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    if test_running == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::WebTestRunning));
                    }
                    if let Some((result_id, outcome)) = &test_result
                        && *result_id == provider.id
                    {
                        match outcome {
                            Ok(results) if results.is_empty() => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    i18n::t(lang, Key::WebTestEmpty),
                                );
                            }
                            Ok(results) => {
                                ui.weak(format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::WebTestDone),
                                    results.len()
                                ));
                            }
                            Err(error) => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("{}: {error}", i18n::t(lang, Key::WebTestFailed)),
                                );
                            }
                        }
                    }
                });
            }
            if ui.button(i18n::t(lang, Key::WebAddProvider)).clicked() {
                let id = self
                    .book
                    .web_providers
                    .iter()
                    .map(|provider| provider.id)
                    .max()
                    .unwrap_or(0)
                    + 1;
                self.book
                    .web_providers
                    .push(crate::websearch::WebProvider::new(id, kind));
                changed = true;
            }
            ui.separator();
        }
        if let Some(provider) = test_request {
            let query = "Ziel harness".to_owned();
            // Fetch tests extract this page; the provider's endpoint field is
            // the API address and must not be posted as the target URL.
            let target = (provider.kind == crate::websearch::WebKind::Fetch)
                .then(|| self.controls.web_test_url.trim().to_owned());
            if target.as_deref().is_some_and(str::is_empty) {
                self.controls.web_test_result = Some((
                    provider.id,
                    Err(i18n::t(lang, Key::WebTestUrlMissing).into()),
                ));
            } else {
                self.controls.web_test = Some((
                    provider.id,
                    crate::websearch::spawn(
                        ui.ctx(),
                        provider,
                        query,
                        target,
                        crate::websearch::DEFAULT_SEARCH_COUNT,
                    ),
                ));
            }
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::WebGuide);
        }
        if let Some(id) = remove {
            self.book.web_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Web(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    /// Speech-to-text providers. The adapter receives recorded audio through
    /// the shared Rhai HTTP layer; the test button uses a silent sample so it
    /// never opens the microphone from the settings page.
    pub(crate) fn voice_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.voice_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.voice_test_result = Some((id, outcome));
            self.controls.voice_test = None;
        }
        ui.heading(i18n::t(lang, Key::VoiceProvidersTitle));
        ui.label(i18n::t(lang, Key::VoiceProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::VoiceAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        changed |= labeled_input(ui, i18n::t(lang, Key::VoiceLanguage), |ui, label_id| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.book.voice_language)
                    .hint_text(i18n::t(lang, Key::VoiceLanguageAuto))
                    .desired_width(120.),
            );
            let field = field.labelled_by(label_id);
            field.changed()
        });
        ui.weak(i18n::t(lang, Key::VoiceLanguageHint));
        ui.weak(i18n::t(lang, Key::VoiceTestHint));

        let language = self.book.voice_language.clone();
        let active_id =
            crate::voice::active_provider(&self.book.voice_providers).map(|provider| provider.id);
        let test_running = self.controls.voice_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.voice_test_result.clone();
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        for provider in self.book.voice_providers.iter_mut() {
            crate::widgets::settings_card(ui, |ui| {
                labeled_row(ui, button_row_height(ui), |ui| {
                    let name =
                        ui.add(egui::TextEdit::singleline(&mut provider.name).desired_width(180.));
                    let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                    changed |= name.changed();
                    if active_id == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::VoiceActive));
                    }
                    if ui.button(i18n::t(lang, Key::VoiceTest)).clicked() {
                        test_request = Some(provider.clone());
                    }
                    let actions = adapter_actions(ui, lang, AdapterScript::Voice(provider.id));
                    open_script = open_script.or(actions.edit);
                    if actions.docs {
                        guide = true;
                    }
                    if actions.delete {
                        remove = Some(provider.id);
                    }
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.endpoint).desired_width(360.),
                    );
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.api_key)
                            .password(true)
                            .desired_width(260.),
                    );
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                if test_running == Some(provider.id) {
                    ui.weak(i18n::t(lang, Key::VoiceTestRunning));
                }
                if let Some((result_id, outcome)) = &test_result
                    && *result_id == provider.id
                {
                    match outcome {
                        Ok(text) if text.is_empty() => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                i18n::t(lang, Key::VoiceTestEmpty),
                            );
                        }
                        Ok(text) => {
                            ui.weak(format!(
                                "{}: {}",
                                i18n::t(lang, Key::VoiceTestDone),
                                text.chars().count()
                            ));
                        }
                        Err(error) => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::VoiceTestFailed),
                                    i18n::transcription_error(lang, *error)
                                ),
                            );
                        }
                    }
                }
            });
        }
        if ui.button(i18n::t(lang, Key::VoiceAddProvider)).clicked() {
            let id = self
                .book
                .voice_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .voice_providers
                .push(crate::voice::VoiceProvider::new(id));
            changed = true;
        }
        if let Some(provider) = test_request {
            self.controls.voice_test = Some((
                provider.id,
                crate::voice::spawn(ui.ctx(), provider, crate::voice::test_clip(), language),
            ));
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::VoiceGuide);
        }
        if let Some(id) = remove {
            self.book
                .voice_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Voice(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    /// Soft-wrap choice for the code/text editor. Kept next to the code theme
    /// because both only affect code rendering, never the app palette.
    pub(crate) fn editor_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::EditorWrapTitle));
        ui.label(i18n::t(lang, Key::EditorWrapHint));
        let current = self.book.editor_wrap;
        let mut next = current;
        for (mode, key) in [
            (crate::editor::SoftWrap::Wrap, Key::EditorWrapSoft),
            (
                crate::editor::SoftWrap::PreferLine,
                Key::EditorWrapPreferLine,
            ),
        ] {
            ui.selectable_value(&mut next, mode, i18n::t(lang, key));
        }
        if next != current {
            self.book.editor_wrap = next;
            self.persist_sessions();
        }
    }

    /// Code-block colors and LSP discovery. Deliberately separate from the app
    /// theme: changing the window palette does not touch these values.
    pub(crate) fn code_tab(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::CodeThemeTitle));
        ui.label(i18n::t(lang, Key::CodeThemeHint));
        let mut theme = self.book.code_theme;
        let mut preset_clicked = false;
        ui.horizontal_wrapped(|ui| {
            for kind in crate::theme::CodeThemeKind::presets() {
                if ui
                    .selectable_label(theme.kind == kind, kind.label())
                    .clicked()
                {
                    theme = crate::theme::CodeTheme::preset(kind);
                    preset_clicked = true;
                }
            }
            if theme.kind == crate::theme::CodeThemeKind::Custom {
                ui.weak(i18n::t(lang, Key::CodePresetCustom));
            }
        });
        let mut color_edited = false;
        let row = |ui: &mut egui::Ui, key: Key, color: &mut egui::Color32| {
            ui.label(i18n::t(lang, key));
            let changed = egui::color_picker::color_edit_button_srgba(
                ui,
                color,
                egui::color_picker::Alpha::Opaque,
            )
            .changed();
            ui.end_row();
            changed
        };
        egui::Grid::new("code-theme-colors")
            .num_columns(2)
            .spacing([18., 6.])
            .show(ui, |ui| {
                color_edited |= row(ui, Key::CodeColorBackground, &mut theme.background);
                color_edited |= row(ui, Key::CodeColorBorder, &mut theme.border);
                color_edited |= row(ui, Key::CodeColorSelection, &mut theme.selection);
                color_edited |= row(ui, Key::CodeColorText, &mut theme.text);
                color_edited |= row(ui, Key::CodeColorKeyword, &mut theme.keyword);
                color_edited |= row(ui, Key::CodeColorFunction, &mut theme.function);
                color_edited |= row(ui, Key::CodeColorType, &mut theme.type_name);
                color_edited |= row(ui, Key::CodeColorVariable, &mut theme.variable);
                color_edited |= row(ui, Key::CodeColorString, &mut theme.string);
                color_edited |= row(ui, Key::CodeColorNumber, &mut theme.number);
                color_edited |= row(ui, Key::CodeColorComment, &mut theme.comment);
                color_edited |= row(ui, Key::CodeColorOperator, &mut theme.operator);
                color_edited |= row(ui, Key::CodeColorDecorator, &mut theme.decorator);
            });
        if color_edited {
            theme.kind = crate::theme::CodeThemeKind::Custom;
        }
        if preset_clicked || color_edited {
            self.book.code_theme = theme;
            self.controls.code_theme_dirty = true;
            ui.ctx().request_repaint();
        }
        if self.controls.code_theme_dirty && !ui.input(|input| input.pointer.primary_down()) {
            self.persist_sessions();
            self.controls.code_theme_dirty = false;
        }

        ui.separator();
        ui.label(i18n::t(lang, Key::CodePreview));
        let sample = "fn main() {\n    let answer: i32 = 42;\n    println!(\"hello\");\n}\n";
        let highlight = crate::code_block::Highlight::lexical(Some("rust"), sample);
        ui.push_id("code-theme-preview", |ui| {
            crate::code_block::show(ui, art, theme, lang, "rust", sample, &highlight);
        });

        ui.separator();
        ui.label(i18n::t(lang, Key::CodeHighlightLexical));
    }

    /// Editable TOML settings plus the AI assistant. The file/storage is the
    /// shared source for every configuration surface; buttons here apply the
    /// same validated path used by external hot reload.
    pub(crate) fn config_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        let session = &self.book.sessions[self.selected];
        let real_model = !session.config.is_local_demo();
        let model_label = session
            .config
            .selected_model(&self.controls.catalog)
            .map(|model| model.label.clone());
        let mut reload = false;
        let mut save = false;
        let mut load_external = false;
        let mut send_ai = false;
        let mut stop_ai = false;
        let mut apply_ai = false;
        {
            let state = &mut self.controls.config;
            ui.heading(i18n::t(lang, Key::ConfigTitle));
            ui.label(i18n::t(lang, Key::ConfigHint));
            ui.weak(format!(
                "{}: {}",
                i18n::t(lang, Key::ConfigStorage),
                state.io.label()
            ));
            ui.horizontal_wrapped(|ui| {
                if ui.button(i18n::t(lang, Key::ConfigReload)).clicked() {
                    reload = true;
                }
                if ui.button(i18n::t(lang, Key::ConfigSave)).clicked() {
                    save = true;
                }
                if state.dirty() {
                    ui.weak(i18n::t(lang, Key::EditorUnsaved));
                }
            });
            if state.pending_external.is_some() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    i18n::t(lang, Key::ConfigConflict),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button(i18n::t(lang, Key::ConfigLoadExternal)).clicked() {
                        load_external = true;
                    }
                    if ui.button(i18n::t(lang, Key::ConfigKeepMine)).clicked() {
                        save = true;
                    }
                });
            }
            if let Some(error) = &state.error {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
            if let Some(notice) = &state.notice {
                ui.weak(notice);
            }
            let editor = egui::ScrollArea::vertical()
                .id_salt("config-editor-scroll")
                .max_height(360.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let editor = ui.add(
                        egui::TextEdit::multiline(&mut state.editor)
                            .code_editor()
                            .desired_rows(12)
                            .desired_width(f32::INFINITY),
                    );
                    let editor = editor.accessible_name(i18n::t(lang, Key::ConfigTitle));
                    clipboard::edit_menu(&editor, scale);
                });
            let _ = editor;

            ui.separator();
            ui.heading(i18n::t(lang, Key::ConfigAiTitle));
            ui.label(i18n::t(lang, Key::ConfigAiHint));
            ui.label(format!(
                "{}: {}",
                i18n::t(lang, Key::ConfigAiModel),
                model_label
                    .as_deref()
                    .unwrap_or(i18n::t(lang, Key::LocalDemoNoModel))
            ));
            if !real_model || model_label.is_none() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    i18n::t(lang, Key::ConfigAiNoModel),
                );
            }
            labeled_input(ui, i18n::t(lang, Key::ConfigAiRequest), |ui, label_id| {
                let request = ui.add(
                    egui::TextEdit::multiline(&mut state.ai_request)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text(i18n::t(lang, Key::ConfigAiRequestHint)),
                );
                let request = request.labelled_by(label_id);
                clipboard::edit_menu(&request, scale);
            });
            let running = state.ai.as_ref().is_some_and(|ai| !ai.done);
            let can_send = real_model
                && model_label.is_some()
                && !running
                && !state.ai_request.trim().is_empty();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        can_send,
                        egui::Button::new(i18n::t(lang, Key::ConfigAiSend)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    send_ai = true;
                }
                if running && ui.button(i18n::t(lang, Key::ConfigAiStop)).clicked() {
                    stop_ai = true;
                }
                if !running
                    && state
                        .ai
                        .as_ref()
                        .is_some_and(|ai| ai.done && ai.handled && ai.error.is_none())
                    && ui.button(i18n::t(lang, Key::ConfigAiApply)).clicked()
                {
                    apply_ai = true;
                }
            });
            if let Some(ai) = &state.ai {
                if !ai.done {
                    ui.weak(i18n::t(lang, Key::ConfigAiRunning));
                }
                if let Some(error) = &ai.error {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("{}: {error}", i18n::t(lang, Key::ConfigAiFailed)),
                    );
                }
                if !ai.output.is_empty() {
                    egui::CollapsingHeader::new(i18n::t(lang, Key::ConfigAiOutput))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("config-ai-output")
                                .max_height(160.)
                                .show(ui, |ui| {
                                    ui.monospace(&ai.output);
                                });
                        });
                }
            }
        }
        if reload {
            self.reload_config_from_store(ui.ctx());
        }
        if save || apply_ai {
            self.save_config_from_editor(ui.ctx());
        }
        if load_external && let Some(text) = self.controls.config.pending_external.take() {
            self.apply_external_config(text, ui.ctx());
        }
        if stop_ai {
            if let Some(ai) = &mut self.controls.config.ai {
                ai.cancel();
            }
            ui.ctx().request_repaint();
        }
        if send_ai {
            self.start_config_ai(ui.ctx());
        }
    }

    pub(crate) fn stage_config_request(&mut self, request: String) -> bool {
        if self.controls.config.ai.as_ref().is_some_and(|ai| !ai.done) {
            self.status =
                Notice::Error(i18n::t(self.book.language, Key::ConfigAskInProgress).into());
            return false;
        }
        self.controls.config.ai_request = request;
        self.controls.tab = Tab::Config;
        self.controls.show_more = true;
        true
    }

    pub(crate) fn orchestration_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::TabOrchestration));
        ui.label(i18n::t(lang, Key::OrchestrationHint));
        ui.monospace("review_model = { provider = \"…\", model = \"…\" }");
        if ui
            .button(i18n::t(lang, Key::OrchestrationAsk))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.stage_config_request(i18n::t(lang, Key::OrchestrationExample).into());
        }
    }

    /// Prompt tabs commit through the same TOML decoder/validator. Merge into
    /// the applied document rather than regenerating unrelated settings. A
    /// full-editor draft or a disk change always wins over this scoped save.
    pub(crate) fn save_prompt(
        &mut self,
        prompt: Prompt,
        original: &str,
        text: &str,
    ) -> Result<(), String> {
        let state = &mut self.controls.config;
        if self.book.prompts.get(prompt) != original
            || state.dirty()
            || state.pending_external.is_some()
            || state
                .io
                .read()?
                .as_deref()
                .is_some_and(|disk| disk != state.applied)
        {
            return Err(i18n::t(self.book.language, Key::ConfigConflict).into());
        }
        let mut document = Document::parse(&state.applied)?;
        document.prompts.set(prompt, text);
        document.prompts = document.prompts.complete();
        document.validate(&self.book)?;
        let serialized = document.to_toml()?;
        state.io.write(&serialized)?;
        self.book.prompts = document.prompts.into_overrides();
        state.mark_applied(serialized);
        Ok(())
    }

    pub(crate) fn start_config_ai(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        if self.controls.config.pending_external.is_some() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigConflict).into());
            return;
        }
        let request = self.controls.config.ai_request.trim().to_owned();
        if request.is_empty() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNeedRequest).into());
            return;
        }
        let editor = self.controls.config.editor.clone();
        if editor.len() > 128 * 1024 {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiTooLarge).into());
            return;
        }
        let session = &self.book.sessions[self.selected];
        let Some(model) = session
            .config
            .selected_model(&self.controls.catalog)
            .cloned()
        else {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        };
        if session.config.is_local_demo() {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        }
        let Some(provider) = self.book.model_provider(&model.key.provider).cloned() else {
            self.controls.config.error = Some(i18n::t(lang, Key::ConfigAiNoModel).into());
            return;
        };
        let model_keys = self
            .controls
            .catalog
            .iter()
            .map(|model| &model.key)
            .filter(|key| self.book.model_provider(&key.provider).is_some())
            .collect::<Vec<_>>();
        let models = match serde_json::to_string(&model_keys) {
            Ok(models) => models,
            Err(error) => {
                self.controls.config.error = Some(error.to_string());
                return;
            }
        };
        let book_baseline = match Document::from_book(&self.book).to_toml() {
            Ok(text) => text,
            Err(error) => {
                self.controls.config.error = Some(error);
                return;
            }
        };
        let input = config_ui::ProposalInput {
            editor: &editor,
            book_baseline,
            request: &request,
            guidance: self.book.prompts.get(Prompt::ConfigAssistant),
            active_root: session.threads[0].id,
            models: &models,
        };
        match config_ui::start(&provider, &model, input) {
            Ok(assistant) => {
                self.controls.config.ai = Some(assistant);
                self.controls.config.error = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigAiRunning).into());
                ctx.request_repaint();
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn poll_config_ai(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let Some(ai) = self.controls.config.ai.as_mut() else {
            return;
        };
        ai.poll();
        let done = ai.done;
        let handled = ai.handled;
        if !done || handled {
            if !done {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        ai.handled = true;
        if ai.error.is_none()
            && (!Document::from_book(&self.book)
                .to_toml()
                .is_ok_and(|book| ai.is_for(&self.controls.config.editor, &book))
                || self.controls.config.pending_external.is_some()
                || !self.controls.config.io.read().is_ok_and(|disk| {
                    disk.as_deref() == Some(self.controls.config.applied.as_str())
                }))
        {
            let error = i18n::t(lang, Key::ConfigProposalStale);
            ai.error = Some(error.into());
            self.controls.config.error = Some(error.into());
            ctx.request_repaint();
            return;
        }
        let output = ai.output.clone();
        let error = ai.error.clone();
        if let Some(error) = error {
            self.controls.config.error =
                Some(format!("{}: {error}", i18n::t(lang, Key::ConfigAiFailed)));
            return;
        }
        let text = config_ui::strip_fences(&output);
        match Document::parse(&text).and_then(|document| document.validate(&self.book)) {
            Ok(()) => {
                self.controls.config.editor = text;
                self.controls.config.error = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigAiLoaded).into());
            }
            Err(error) => {
                // Keep the invalid proposal in its preview only. Do not offer
                // Apply or replace the user's in-progress configuration.
                ai.error = Some(error.clone());
                self.controls.config.error = Some(error);
            }
        }
        ctx.request_repaint();
    }

    /// Validates, optionally writes, then applies a TOML document. The write
    /// happens before the in-memory apply so a failed write cannot leave the UI
    /// showing settings that were never persisted.
    pub(crate) fn install_config(
        &mut self,
        text: &str,
        write: bool,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let document = Document::parse(text)?;
        document.validate(&self.book)?;
        if write {
            self.controls.config.io.write(text)?;
        }
        document.apply(&mut self.book)?;
        self.persist_state_only();
        self.after_config_change(ctx);
        Ok(())
    }

    pub(crate) fn after_config_change(&mut self, ctx: &egui::Context) {
        // The TOML is the source of truth for UI size/theme too, so applying it
        // must update egui's global styles and palette, not just the Book.
        crate::theme::apply_ui_font_size(ctx, self.book.font_size);
        if self.book.theme != self.theme_kind {
            self.apply_theme_kind(ctx, self.book.theme, crate::layout_scale(ctx));
        }
        // Formula textures are sized from the font scale; re-warm the visible
        // session after any config apply instead of keeping old-size rasters.
        self.warmed_thread = None;
        self.keymap = crate::keymap::Keymap::from_records(&self.book.keybindings);
        let providers = self
            .book
            .model_providers
            .iter()
            .filter_map(|provider| provider.endpoint_id())
            .collect::<HashSet<_>>();
        self.controls
            .catalog
            .retain(|model| providers.contains(&model.key.provider));
        self.controls.workspace_context.clear();
        self.controls.file_trees.clear();
        self.controls.file_tree_states.clear();
        ctx.request_repaint();
    }

    pub(crate) fn save_config_from_editor(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        let text = self.controls.config.editor.clone();
        match self.install_config(&text, true, ctx) {
            Ok(()) => {
                self.controls.config.mark_applied(text);
                self.controls.config.ai = None;
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigSaved).into());
                self.status = Notice::Text(i18n::t(lang, Key::ConfigSaved).into());
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn reload_config_from_store(&mut self, ctx: &egui::Context) {
        let lang = self.book.language;
        match self.controls.config.io.read() {
            Ok(Some(text)) => {
                if text == self.controls.config.applied {
                    self.controls.config.notice = Some(i18n::t(lang, Key::ConfigReloaded).into());
                    return;
                }
                self.controls.config.observed = text.clone();
                match self.install_config(&text, false, ctx) {
                    Ok(()) => {
                        self.controls.config.mark_applied(text);
                        self.controls.config.notice =
                            Some(i18n::t(lang, Key::ConfigReloaded).into());
                        self.status = Notice::Text(i18n::t(lang, Key::ConfigReloaded).into());
                    }
                    Err(error) => {
                        self.controls.config.editor = text;
                        self.controls.config.error = Some(error.clone());
                        self.status = Notice::Error(error.into());
                    }
                }
            }
            Ok(None) => {
                self.controls.config.error = Some(i18n::t(lang, Key::ConfigMissing).into());
            }
            Err(error) => {
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    pub(crate) fn apply_external_config(&mut self, text: String, ctx: &egui::Context) {
        let lang = self.book.language;
        match self.install_config(&text, false, ctx) {
            Ok(()) => {
                self.controls.config.mark_applied(text);
                self.controls.config.notice = Some(i18n::t(lang, Key::ConfigReloaded).into());
                self.status = Notice::Text(i18n::t(lang, Key::ConfigReloaded).into());
            }
            Err(error) => {
                self.controls.config.editor = text.clone();
                self.controls.config.observed = text;
                self.controls.config.error = Some(error.clone());
                self.status = Notice::Error(error.into());
            }
        }
    }

    /// Polls the file/sessionStorage mirror. External changes apply only to a
    /// clean editor; otherwise the conflict is surfaced and the user chooses.
    pub(crate) fn poll_config(&mut self, ctx: &egui::Context) {
        self.poll_config_ai(ctx);
        if !self.controls.config.io.watches() {
            return;
        }
        let now = ctx.input(|input| input.time);
        if now < self.controls.config.last_poll + config_ui::POLL_INTERVAL {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            return;
        }
        self.controls.config.last_poll = now;
        let read = self.controls.config.io.read();
        match read {
            Ok(Some(text)) if text != self.controls.config.observed => {
                self.controls.config.observed = text.clone();
                if self.controls.config.dirty() {
                    self.controls.config.pending_external = Some(text);
                    self.controls.config.notice =
                        Some(i18n::t(self.book.language, Key::ConfigConflict).into());
                } else {
                    self.apply_external_config(text, ctx);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => {
                if !self.controls.config.observed.is_empty() {
                    self.controls.config.observed.clear();
                    self.controls.config.error =
                        Some(i18n::t(self.book.language, Key::ConfigMissing).into());
                }
            }
            Err(error) => {
                let error = error.to_string();
                if self.controls.config.error.as_deref() != Some(error.as_str()) {
                    self.controls.config.error = Some(error);
                }
            }
        }
    }

    pub(crate) fn memory_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("User 记忆");
        ui.label("只有点击回答下方的加入按钮才会保存；可供其他主会话参考。");
        if self.book.user_memory.is_empty() {
            ui.weak("暂无手动记忆");
        }
        let mut remove = None;
        for (index, entry) in self.book.user_memory.iter().enumerate().rev() {
            egui::CollapsingHeader::new(memory_title(&entry.pair.question))
                .id_salt(("user-memory", index))
                .show(ui, |ui| {
                    ui.label(&entry.pair.question);
                    ui.label(&entry.pair.answer);
                    if ui.button("移除这条 User 记忆").clicked() {
                        remove = Some(index);
                    }
                });
        }
        if let Some(index) = remove {
            self.book.user_memory.remove(index);
            self.persist_sessions();
        }
        ui.separator();
        ui.heading("工作区记忆");
        for (index, workspace) in self
            .book
            .workspaces
            .iter()
            .enumerate()
            .filter(|(_, w)| w.auto_memory)
        {
            egui::CollapsingHeader::new(&workspace.title)
                .id_salt(("workspace-memory", index))
                .default_open(false)
                .show(ui, |ui| {
                    let limit = self.controls.memory_pages.entry(index).or_insert(PAGE_SIZE);
                    match self.book.workspace_memory(index, &mut *self.store, *limit) {
                        Ok(memory) if memory.is_empty() => {
                            ui.weak("暂无完成的问答");
                        }
                        Ok(memory) => {
                            let mut more = false;
                            for (group, (title, pairs)) in memory.into_iter().enumerate() {
                                more |= pairs.len() == *limit;
                                egui::CollapsingHeader::new(title)
                                    .id_salt(group)
                                    .show(ui, |ui| {
                                        for pair in pairs.iter().rev() {
                                            ui.label(&pair.question);
                                            ui.label(&pair.answer);
                                            ui.separator();
                                        }
                                    });
                            }
                            if more && ui.button("显示更早的工作区记忆").clicked() {
                                *limit += PAGE_SIZE;
                            }
                        }
                        Err(error) => {
                            ui.label(error);
                        }
                    }
                });
        }
    }
}
