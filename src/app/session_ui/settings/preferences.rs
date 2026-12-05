use super::*;

impl Harness {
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
