use super::super::*;

impl Harness {
    pub(crate) fn paint_panes(&mut self, ui: &mut egui::Ui, art: &Art<'_>, bounds: Rect) {
        self.terminal_pane_rects.clear();
        self.pane_bounds = Rect::from_min_size(
            Pos2::new(
                (bounds.min.x - art.origin.x) / art.scale,
                (bounds.min.y - art.origin.y) / art.scale,
            ),
            bounds.size() / art.scale,
        );
        // Move the dock out while rendering: the tab viewer needs `&mut self` for the
        // chat/terminal/file views, which cannot coexist with borrowing the dock out of
        // `self.panes`. It is restored right after the dock area is drawn.
        let mut dock = self.panes.take_dock();
        let style = dock_style(ui, art);
        let outer_clip = ui.clip_rect();
        let focused_rect = ui
            .scope_builder(
                egui::UiBuilder::new().id_salt("pane-dock").max_rect(bounds),
                |ui| {
                    ui.shrink_clip_rect(bounds);
                    let mut viewer = PaneViewer { harness: self, art };
                    DockArea::new(&mut dock)
                        .style(style)
                        .show_add_buttons(false)
                        .show_add_popup(false)
                        .show_close_buttons(true)
                        .show_leaf_close_all_buttons(false)
                        .show_leaf_collapse_buttons(false)
                        .show_secondary_button_hint(false)
                        .tab_context_menus(false)
                        // egui_dock's arrangement gestures: drag a tab onto another
                        // pane (or its edge preview) to move/re-split it, and drag
                        // separators to resize. Floating windows stay disabled.
                        .draggable_tabs(true)
                        .allowed_splits(AllowedSplits::All)
                        .show_inside(ui, &mut viewer);
                    dock.find_active_focused().map(|(rect, _)| rect)
                },
            )
            .inner;
        self.panes.put_dock(dock);
        // egui_dock removes the tab itself, so only run the shared cleanup when
        // the tab is actually gone. The list is filled by close events during
        // the draw (close button, middle click, context menu), not by a
        // per-frame comparison of the whole dock.
        for (id, content) in std::mem::take(&mut self.pending_dock_closes) {
            if self.panes.content_of(id).is_none() {
                self.release_tab_state(id, &content);
            }
        }
        self.panes.record_layout(art.origin, art.scale);
        // A click whose terminal tab was not drawn this frame (tab switched or
        // pane closed) must not leak into a later pane or frame. While the tab
        // is drawn the anchor stays so the popup can survive across frames.
        if let Some((id, _)) = self.terminal_context_click
            && !self
                .terminal_pane_rects
                .iter()
                .any(|(pane_id, _)| *pane_id == id)
        {
            self.terminal_context_click = None;
            self.terminal_menu_fresh = false;
        }
        ui.set_clip_rect(outer_clip);
        if let Some(pointer) = ui.ctx().input(|input| input.pointer.hover_pos())
            && let Some(cursor) = self.panes.resize_cursor(pointer, art.scale)
        {
            ui.ctx().set_cursor_icon(cursor);
        }
        if let Some(rect) = focused_rect {
            self.panes.record_focus(rect, art.origin, art.scale);
            paint_focus_glow(
                ui.painter(),
                rect,
                10. * art.scale,
                Color32::from_rgba_unmultiplied(154, 205, 50, 96),
            );
            ui.painter().rect_stroke(
                rect,
                0,
                Stroke::new(2. * art.scale, art.colors.ink),
                StrokeKind::Inside,
            );
        }
        if let Some(content) = self.pending_view.take() {
            self.focus_prompt_editor = match content {
                PaneContent::PromptEditor(prompt) => Some(prompt),
                _ => None,
            };
            self.panes.show_view(content, self.pane_bounds);
            ui.ctx().request_repaint();
        }
        // Persist this frame's dock arrangement. Dragging a separator defers
        // the write until the pointer is released.
        self.sync_layout(ui.ctx());
        self.flush_layout(ui.ctx());
    }

    pub(crate) fn paint_work_pane(
        &self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        content: &PaneContent,
    ) {
        ui.painter().rect_filled(screen, 0, art.colors.paper);
        let label = match content {
            PaneContent::Diff => "diff",
            PaneContent::Usage => "Usage",
            _ => return,
        };
        ui.painter().text(
            screen.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(36. * art.font_scale),
            art.colors.ink,
        );
        // The placeholder is painted, so expose it as its own label node;
        // otherwise an agent opening Diff/Usage sees an empty pane.
        crate::a11y::painted_label(ui, ui.scope_id().with("work-pane-label"), screen, label);
    }

    pub(crate) fn paint_files(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        pane_id: u64,
    ) {
        let lang = self.book.language;
        let root = self.workspace_root(self.selected);
        if let Some(root) = root.as_ref() {
            self.ensure_file_tree(root);
        }
        let tree = root
            .as_ref()
            .and_then(|root| self.controls.file_trees.get(root));
        // Expansion/selection/scroll are per Files tab, so key them by
        // `(session root thread, tab id)`. Sharing one state per workspace root
        // would drag every Files view in every pane along when one folder is
        // toggled.
        let thread = self.book.sessions[self.selected].thread().id;
        let state_key = (thread, pane_id);
        // The tree state is taken out for the frame so the buttons, the tree
        // view and `self`'s other borrows can coexist; it is put back below.
        let mut tree_state = root.as_ref().map(|_| {
            self.controls
                .file_tree_states
                .remove(&state_key)
                .unwrap_or_default()
        });
        let mut picked = None;
        let context_click = self.tree_context_click;
        let mut context_consumed = false;
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("files-view", state_key))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                picked = egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        let button_tree = tree.and_then(|result| result.as_ref().ok());
                        ui.horizontal(|ui| {
                            ui.heading(i18n::t(lang, Key::ViewFiles));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let collapse = art.flow_button(
                                        ui,
                                        "files-collapse-all",
                                        "chevrons-down-up",
                                        20.,
                                        i18n::t(lang, Key::FileTreeCollapseAll),
                                    );
                                    if collapse.clicked()
                                        && let (Some(tree), Some(state)) =
                                            (button_tree, tree_state.as_mut())
                                    {
                                        set_all_open(tree, state, false);
                                    }
                                    let expand = art.flow_button(
                                        ui,
                                        "files-expand-all",
                                        "chevrons-up-down",
                                        20.,
                                        i18n::t(lang, Key::FileTreeExpandAll),
                                    );
                                    if expand.clicked()
                                        && let (Some(tree), Some(state)) =
                                            (button_tree, tree_state.as_mut())
                                    {
                                        set_all_open(tree, state, true);
                                    }
                                },
                            );
                        });
                        if root.is_none() {
                            ui.weak(i18n::t(lang, Key::FileTreeUnavailable));
                            return None;
                        }
                        let tree = match tree {
                            Some(Ok(tree)) => tree,
                            Some(Err(error)) => {
                                ui.weak(i18n::t(lang, Key::FileTreeUnavailable))
                                    .on_hover_text(error);
                                return None;
                            }
                            None => {
                                ui.weak(i18n::t(lang, Key::FileTreeUnavailable));
                                return None;
                            }
                        };
                        if tree.children.is_empty() {
                            ui.weak(i18n::t(lang, Key::FileTreeEmpty));
                            return None;
                        }
                        let opened = std::cell::RefCell::new(None::<String>);
                        let rows = std::cell::RefCell::new(Vec::<(Rect, String)>::new());
                        let a11y_rows = std::cell::RefCell::new(Vec::<A11yTreeRow>::new());
                        let tree_id = ui.make_persistent_id(("files-tree", state_key));
                        let menu_key = tree_id.with("menu-file");
                        let tree_ctx = TreeCtx {
                            art,
                            rows: &rows,
                            a11y_rows: &a11y_rows,
                            default_open: self.book.file_tree_default,
                        };
                        egui::ScrollArea::vertical()
                            .id_salt(("files-scroll", state_key))
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                let actions = if let Some(state) = tree_state.as_mut() {
                                    let (_, actions) = TreeView::new(tree_id)
                                        .allow_drag_and_drop(false)
                                        .default_node_height(Some(art.sidebar_row_height(26.)))
                                        .fill_available_height(false)
                                        .show_state(ui, state, |builder| {
                                            show_file_tree(tree, builder, &tree_ctx, 0);
                                        });
                                    actions
                                } else {
                                    Vec::new()
                                };
                                for action in actions {
                                    if let TreeAction::Activate(activate) = action {
                                        for path in activate.selected {
                                            // Markdown keeps its rendered view; every
                                            // other text file opens in the editor.
                                            *opened.borrow_mut() = Some(path);
                                        }
                                    }
                                }
                                // `egui_ltreeview` 0.10 draws rows without
                                // AccessKit nodes. Overlay a focusable tree item
                                // on each visible row so AT-SPI/UIA clients can
                                // read the tree and activate rows semantically.
                                let row_actions = {
                                    let rows = a11y_rows.borrow();
                                    expose_file_tree_rows(ui, tree_id, &rows, |path| {
                                        tree_state.as_ref().is_some_and(|state| {
                                            state.selected().iter().any(|item| item == path)
                                        })
                                    })
                                };
                                for action in row_actions {
                                    match action {
                                        FileRowAction::Open(path) => {
                                            *opened.borrow_mut() = Some(path);
                                        }
                                        FileRowAction::SetOpen(path, open) => {
                                            if let Some(state) = tree_state.as_mut() {
                                                state.set_openness(path, open);
                                            }
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                }
                                let secondary_now = context_click.is_some();
                                if let Some(pointer) = context_click
                                    && let Some((row, file)) = rows
                                        .borrow()
                                        .iter()
                                        .find(|(rect, _)| rect.contains(pointer))
                                        .map(|(rect, file)| (*rect, file.clone()))
                                {
                                    ui.data_mut(|data| {
                                        data.insert_temp(menu_key, file);
                                        data.insert_temp(menu_key.with("rect"), row);
                                    });
                                    context_consumed = true;
                                }
                                if let Some(file) =
                                    ui.data(|data| data.get_temp::<String>(menu_key))
                                {
                                    let row = ui
                                        .data(|data| data.get_temp::<Rect>(menu_key.with("rect")))
                                        .unwrap_or(screen);
                                    let menu_row = ui.interact(
                                        row,
                                        ui.make_persistent_id(("files-menu-row", file.clone())),
                                        egui::Sense::click(),
                                    );
                                    menu_row.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            i18n::t(lang, Key::OpenFile),
                                        )
                                    });
                                    let shown = styled_context_menu(
                                        &menu_row,
                                        secondary_now,
                                        art.scale,
                                        |ui| {
                                            if ui.button(i18n::t(lang, Key::OpenFile)).clicked() {
                                                *opened.borrow_mut() = Some(file.clone());
                                                ui.data_mut(|data| {
                                                    data.remove_temp::<String>(menu_key);
                                                });
                                                ui.close();
                                            }
                                        },
                                    );
                                    if shown.is_none() && !secondary_now {
                                        ui.data_mut(|data| {
                                            data.remove_temp::<String>(menu_key);
                                        });
                                    }
                                }
                            });
                        opened.into_inner()
                    })
                    .inner;
            },
        );
        if let Some(relative) = picked {
            self.open_workspace_file(&relative);
        }
        if let Some(state) = tree_state {
            self.controls.file_tree_states.insert(state_key, state);
        }
        if context_consumed {
            self.tree_context_click = None;
        }
    }

    pub(crate) fn open_workspace_file(&mut self, relative: &str) {
        let lang = self.book.language;
        let Some(root) = self.workspace_root(self.selected) else {
            self.status = i18n::t(lang, Key::FileTreeUnavailable).into();
            return;
        };
        let path = root.join(relative);
        if is_markdown(relative) {
            if self.markdown_docs.contains_key(&path) {
                self.request_view(PaneContent::Markdown(path));
                return;
            }
            match read_markdown(&root, &path, lang) {
                Ok(text) => {
                    self.markdown_docs.insert(path.clone(), Ok(text));
                    self.request_view(PaneContent::Markdown(path));
                }
                Err(error) => self.status = error.into(),
            }
            return;
        }
        if self.editor_docs.contains_key(&path) {
            self.request_view(PaneContent::Editor(path));
            return;
        }
        match editor::read(&root, &path, lang) {
            Ok(doc) => {
                self.editor_docs.insert(path.clone(), Ok(doc));
                self.request_view(PaneContent::Editor(path));
            }
            Err(error) => self.status = error.into(),
        }
    }

    /// Renders the bundled adapter authoring guide with the same Markdown/math
    /// pipeline as files and answers. Every Rhai-backed API section uses this
    /// one painter so its documentation stays discoverable and current.
    pub(crate) fn paint_adapter_guide(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        salt: &'static str,
        title: Key,
        guide: &'static str,
    ) {
        let lang = self.book.language;
        let scroll_id = ui.make_persistent_id(salt);
        ui.scope_builder(
            egui::UiBuilder::new().id_salt(salt).max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        ui.heading(i18n::t(lang, title));
                        let mut caches = markdown::MarkdownCaches {
                            markdown: &mut self.md_cache,
                            mermaid: &mut self.mermaid,
                            math: &self.math,
                            code: &self.code,
                            code_theme: self.book.code_theme,
                            favicons: &mut self.favicons,
                        };
                        markdown::show_scrollable(ui, art, lang, &mut caches, scroll_id, guide);
                    });
            },
        );
    }

    pub(crate) fn paint_web_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "web-adapter-guide",
            Key::WebAdapterGuide,
            crate::websearch::ADAPTER_GUIDE,
        );
    }

    /// Renders the speech adapter guide with the shared Markdown pipeline.
    pub(crate) fn paint_voice_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "voice-adapter-guide",
            Key::VoiceAdapterGuide,
            crate::voice::VOICE_GUIDE,
        );
    }

    pub(crate) fn paint_image_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "image-adapter-guide",
            Key::ImageAdapterGuide,
            crate::vision::ADAPTER_GUIDE,
        );
    }

    pub(crate) fn paint_doc_guide(&mut self, ui: &mut egui::Ui, art: &Art<'_>, screen: Rect) {
        self.paint_adapter_guide(
            ui,
            art,
            screen,
            "doc-adapter-guide",
            Key::DocAdapterGuide,
            crate::documents::ADAPTER_GUIDE,
        );
    }

    /// Code/text editor tab. Save errors stay in the status line; a successful
    /// save only clears the dirty marker and confirms in the status line.
    pub(crate) fn paint_editor(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        path: &Path,
    ) {
        let lang = self.book.language;
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("editor-view", path))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| match self.editor_docs.get_mut(path) {
                        Some(Ok(doc)) => {
                            let save = editor::show(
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
                            );
                            if save {
                                match editor::save(path, &doc.text) {
                                    Ok(()) => {
                                        doc.mark_saved();
                                        self.status = i18n::t(lang, Key::EditorSaved).into();
                                    }
                                    Err(error) => {
                                        self.status = format!(
                                            "{}：{error}",
                                            i18n::t(lang, Key::EditorSaveFailed)
                                        )
                                        .into();
                                    }
                                }
                            }
                        }
                        Some(Err(error)) => {
                            ui.weak(i18n::t(lang, Key::EditorUnavailable))
                                .on_hover_text(error.as_str());
                        }
                        None => {
                            ui.weak(i18n::t(lang, Key::EditorUnavailable));
                        }
                    });
            },
        );
    }

    pub(crate) fn paint_markdown(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        screen: Rect,
        path: &Path,
    ) {
        let title = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Markdown")
            .to_owned();
        let scroll_id = ui.make_persistent_id(("markdown-scroll", path));
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("markdown-view", path))
                .max_rect(screen),
            |ui| {
                ui.shrink_clip_rect(screen);
                ui.painter().rect_filled(screen, 0, art.colors.paper);
                roomy_style(ui.style_mut(), art.scale);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same((10. * art.scale) as i8))
                    .show(ui, |ui| {
                        ui.heading(title);
                        ui.weak(path.display().to_string());
                        ui.separator();
                        match self.markdown_docs.get(path) {
                            Some(Ok(text)) if !text.is_empty() => {
                                let mut caches = markdown::MarkdownCaches {
                                    markdown: &mut self.md_cache,
                                    mermaid: &mut self.mermaid,
                                    math: &self.math,
                                    code: &self.code,
                                    code_theme: self.book.code_theme,
                                    favicons: &mut self.favicons,
                                };
                                markdown::show_scrollable(
                                    ui,
                                    art,
                                    self.book.language,
                                    &mut caches,
                                    scroll_id,
                                    text,
                                );
                            }
                            Some(Ok(_)) => {
                                ui.weak(i18n::t(self.book.language, Key::FileTreeEmpty));
                            }
                            Some(Err(error)) => {
                                ui.label(error.as_str());
                            }
                            None => {
                                ui.weak(i18n::t(self.book.language, Key::MarkdownReadFailed));
                            }
                        }
                    });
            },
        );
    }

    pub(crate) fn main_view_actions(&mut self, ui: &mut egui::Ui, art: &Art<'_>, size: Vec2) {
        let c = art.colors;
        let lang = self.book.language;
        let bounds = split_toolbar_bounds(size);
        let toolbar = art.rect(bounds);
        // egui_dock decides whether to focus a leaf by checking
        // `Context::layer_id_at(pos) == its own layer`. That hit-test only sees
        // an Area's rect, and `ui.interact` does not grow it, so without this
        // the Area rect stayed empty and the dock treated the toolbar's empty
        // background as its own surface, focusing the pane underneath. Grow the
        // Area to the toolbar so the whole floating control blocks the dock.
        ui.expand_to_include_rect(toolbar);
        // Claim the whole background so a click that misses a button is
        // swallowed here instead of focusing the pane underneath. `CLICK` (not
        // `click()`) keeps this invisible blocker out of the accessibility tree.
        ui.interact(
            toolbar,
            ui.scope_id().with("main-view-actions-bg"),
            Sense::CLICK,
        );
        // Hard offset block shadow: the toolbar reads as a printed card laid on
        // the pane, with no blur.
        ui.painter().rect_filled(
            toolbar.translate(Vec2::new(3., 3.) * art.scale),
            art.radius(0.),
            art.colors.shadow,
        );
        art.round(ui, bounds, 0., c.sidebar);
        ui.painter().rect_stroke(
            toolbar,
            art.radius(0.),
            Stroke::new(2. * art.scale, c.ink),
            StrokeKind::Inside,
        );
        let columns = art.button(
            ui,
            "split-horizontal",
            "columns",
            [bounds[0] + 11., 23., 24., 24.],
            "左右分屏",
        );

        let rows = art.button(
            ui,
            "split-vertical",
            "rows",
            [bounds[0] + 11., 58., 24., 24.],
            "上下分屏",
        );
        // A plain click opens the view picker for the natural direction; the right-click
        // menu offers both directions. Every choice asks which view the new pane shows,
        // so a split never silently assumes Diff.
        if columns.clicked() {
            self.open_pick_view(Direction::Right);
        }
        if rows.clicked() {
            self.open_pick_view(Direction::Down);
        }
        show_context_menu(&columns, art.scale, |ui| {
            for (key, direction) in [
                (Key::SplitLeft, Direction::Left),
                (Key::SplitRight, Direction::Right),
            ] {
                if ui.button(i18n::t(lang, key)).clicked() {
                    self.open_pick_view(direction);
                    ui.close();
                }
            }
        });
        show_context_menu(&rows, art.scale, |ui| {
            for (key, direction) in [
                (Key::SplitUp, Direction::Up),
                (Key::SplitDown, Direction::Down),
            ] {
                if ui.button(i18n::t(lang, key)).clicked() {
                    self.open_pick_view(direction);
                    ui.close();
                }
            }
        });
    }
}

/// Draws each dock tab's body. It owns a mutable `Harness` borrow so the conversation,
/// terminal and file views can use the same code paths as the rest of the app.
struct PaneViewer<'a, 'b> {
    harness: &'a mut Harness,
    art: &'a Art<'b>,
}

impl PaneViewer<'_, '_> {
    fn title_for(&self, content: &PaneContent) -> WidgetText {
        pane_content_title(self.harness, content).into()
    }
}

impl TabViewer for PaneViewer<'_, '_> {
    type Tab = Pane;

    fn id(&mut self, tab: &mut Pane) -> Id {
        Id::unique(("pane-tab", tab.id))
    }

    fn title(&mut self, tab: &mut Pane) -> WidgetText {
        self.title_for(&tab.content)
    }

    /// Views that manage scrolling internally keep their toolbars outside
    /// the scroll region instead of scrolling the whole tab body.
    fn scroll_bars(&self, tab: &Pane) -> [bool; 2] {
        match tab.content {
            PaneContent::Conversation
            | PaneContent::Files
            | PaneContent::Browser
            | PaneContent::Markdown(_)
            | PaneContent::Editor(_)
            | PaneContent::AdapterScript(_)
            | PaneContent::PromptEditor(_)
            | PaneContent::WebGuide
            | PaneContent::VoiceGuide
            | PaneContent::ImageGuide
            | PaneContent::DocGuide => [false, false],
            PaneContent::Diff | PaneContent::Usage | PaneContent::Terminal => [false, true],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Pane) {
        let body = ui.max_rect();
        match &tab.content {
            PaneContent::Conversation => {
                let left = (body.left() - self.art.origin.x) / self.art.scale;
                let top = (body.top() - self.art.origin.y) / self.art.scale;
                let right = (body.right() - self.art.origin.x) / self.art.scale;
                let bottom = (body.bottom() - self.art.origin.y) / self.art.scale;
                let layout = WindowLayout::in_pane(Vec2::new(right, bottom), left, right, top);
                self.harness.chat(ui, self.art, layout);
            }
            PaneContent::Diff => {
                if self.harness.book.is_repo_session(self.harness.selected) {
                    self.harness
                        .paint_work_pane(ui, self.art, body, &tab.content)
                } else {
                    // A Diff pane opened on a repository node must not keep
                    // showing Git content after switching to a plain node or
                    // Chat session; the tab remains for an easy switch back.
                    ui.painter().rect_filled(body, 0, self.art.colors.paper);
                    let reason = i18n::t(self.harness.book.language, Key::DiffRepoOnly);
                    ui.painter().text(
                        body.center(),
                        egui::Align2::CENTER_CENTER,
                        reason,
                        egui::FontId::proportional(18. * self.art.font_scale),
                        self.art.colors.muted,
                    );
                    crate::a11y::painted_label(
                        ui,
                        ui.scope_id().with("diff-unavailable"),
                        body,
                        reason,
                    );
                }
            }
            PaneContent::Usage => self
                .harness
                .paint_work_pane(ui, self.art, body, &tab.content),
            PaneContent::Files => self.harness.paint_files(ui, self.art, body, tab.id),
            PaneContent::Browser => self.harness.browsers.entry(tab.id).or_default().show(
                ui,
                self.art.scale,
                self.harness.book.language,
            ),
            PaneContent::Markdown(path) => self.harness.paint_markdown(ui, self.art, body, path),
            PaneContent::Editor(path) => self.harness.paint_editor(ui, self.art, body, path),
            PaneContent::AdapterScript(script) => self
                .harness
                .paint_adapter_script(ui, self.art, body, *script),
            PaneContent::PromptEditor(prompt) => self
                .harness
                .paint_prompt_editor(ui, self.art, body, tab.id, *prompt),
            PaneContent::WebGuide => self.harness.paint_web_guide(ui, self.art, body),
            PaneContent::VoiceGuide => self.harness.paint_voice_guide(ui, self.art, body),
            PaneContent::ImageGuide => self.harness.paint_image_guide(ui, self.art, body),
            PaneContent::DocGuide => self.harness.paint_doc_guide(ui, self.art, body),
            PaneContent::Terminal => {
                self.harness.terminal_pane_rects.push((tab.id, body));
                let dark = self.harness.effective_dark();
                let lang = self.harness.book.language;
                let draft = self
                    .harness
                    .terminal_drafts
                    .get(&tab.id)
                    .cloned()
                    .unwrap_or_default();
                let art = self.art;
                let session = self
                    .harness
                    .terminals
                    .entry(tab.id)
                    .or_insert_with(|| terminal::Session::new(ui.ctx(), dark, &draft, lang));
                // Scope the terminal to this tab body so egui_xterm sizes its grid to the
                // pane, not the whole window.
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt(("terminal", tab.id))
                        .max_rect(body),
                    |ui| {
                        ui.shrink_clip_rect(body);
                        ui.painter().rect_filled(
                            body,
                            0,
                            if dark {
                                Color32::from_rgb(18, 20, 24)
                            } else {
                                art.colors.paper
                            },
                        );
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::same((12. * art.scale) as i8))
                            .show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                session.show(ui, dark, lang);
                            });
                    },
                );

                let menu_anchor = match self.harness.terminal_context_click {
                    Some((id, pos)) if id == tab.id => Some(pos),
                    _ => None,
                };
                let mut paste = false;
                let mut settings = false;
                let mut menu_shown = false;
                if let Some(pos) = menu_anchor {
                    let menu_id = Id::unique(("terminal-content-menu", tab.id));
                    let anchor =
                        ui.interact(Rect::from_pos(pos), menu_id.with("anchor"), Sense::hover());
                    let popup = egui::Popup::menu(&anchor);
                    // Force the popup open only on the frame that claimed the
                    // right-click; afterwards egui's open memory keeps it alive
                    // and its own outside-click handling closes it.
                    let popup = if self.harness.terminal_menu_fresh {
                        popup.open_memory(Some(egui::SetOpenCommand::Bool(true)))
                    } else {
                        popup
                    };
                    menu_shown = crate::styled_menu(popup, art.scale, |ui| {
                        if ui
                            .button(i18n::t(lang, Key::TerminalMenuSettings))
                            .clicked()
                        {
                            settings = true;
                            ui.close();
                        }
                        if ui.button(i18n::t(lang, Key::TerminalMenuPaste)).clicked() {
                            paste = true;
                            ui.close();
                        }
                    })
                    .is_some();
                    self.harness.terminal_menu_fresh = false;
                }
                if paste {
                    if let Some(session) = self.harness.terminals.get_mut(&tab.id) {
                        session.paste(ui.ctx());
                    }
                    self.harness.terminal_context_click = None;
                }
                if settings {
                    self.harness.terminal_settings = Some(tab.id);
                    self.harness.terminal_context_click = None;
                    ui.ctx().request_repaint();
                } else if menu_anchor.is_some() && !menu_shown {
                    // The popup closed itself (outside click or Esc).
                    self.harness.terminal_context_click = None;
                }
            }
        }
    }

    fn is_closeable(&self, tab: &Pane) -> bool {
        !tab.content.is_conversation()
    }

    fn closeable(&mut self, tab: &mut Pane) -> bool {
        !tab.content.is_conversation()
    }

    fn on_tab_button(&mut self, tab: &mut Pane, response: &egui::Response) {
        // Expose the same stable pane id used by `harness_pane` to external
        // accessibility clients. A screen reader hears the title with the
        // description, and an agent can correlate an AT-SPI tab/close button
        // with the id reported by `harness_pane list`.
        let description = format!(
            "pane id={} view={}",
            tab.id,
            crate::pane_control::view_name(&tab.content)
        );
        crate::a11y::describe(response, &description);
        let close_id = response.id.with("close-button");
        response
            .ctx
            .accesskit_node_builder(close_id, |node| node.set_description(description));
        // egui_dock's regular close button removes the tab without calling
        // `on_close`. The close button was already interacted with this frame;
        // read its response directly so pointer and AccessKit clicks share the
        // same path, without scanning every tab each frame.
        let close_clicked = response
            .ctx
            .read_response(close_id)
            .is_some_and(|close| close.clicked());
        if !tab.content.is_conversation() && (close_clicked || response.middle_clicked()) {
            self.harness
                .pending_dock_closes
                .push((tab.id, tab.content.clone()));
        }
        if !matches!(tab.content, PaneContent::Terminal) {
            return;
        }
        let lang = self.harness.book.language;
        let scale = self.art.scale;
        let id = tab.id;
        let mut open_settings = false;
        let mut paste = false;
        // egui_xterm owns the terminal-body right-click menu. Attaching this
        // menu to the tab keeps it available without fighting that widget or
        // depending on private crate internals.
        crate::styled_context_menu(response, false, scale, |ui| {
            if ui
                .button(i18n::t(lang, Key::TerminalMenuSettings))
                .clicked()
            {
                open_settings = true;
                ui.close();
            }
            if ui.button(i18n::t(lang, Key::TerminalMenuPaste)).clicked() {
                paste = true;
                ui.close();
            }
        });
        if paste && let Some(session) = self.harness.terminals.get_mut(&id) {
            session.paste(&response.ctx);
        }
        if open_settings {
            self.harness.terminal_settings = Some(id);
            response.ctx.request_repaint();
        }
    }

    fn on_close(&mut self, tab: &mut Pane) -> OnCloseResponse {
        // Context-menu close calls this before egui_dock removes the tab.
        // `paint_panes` releases state after the dock is back so duplicate
        // views keep their buffers, matching `harness_pane` close.
        self.harness
            .pending_dock_closes
            .push((tab.id, tab.content.clone()));
        OnCloseResponse::Close
    }

    fn allowed_in_windows(&self, _tab: &mut Pane) -> bool {
        false
    }

    fn clear_background(&self, _tab: &Pane) -> bool {
        true
    }
}
