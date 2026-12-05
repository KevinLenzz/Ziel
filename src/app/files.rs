use super::super::*;

/// Whether the path has a Markdown extension (case-insensitive).
pub(crate) fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// Reads a workspace file as Markdown. The canonical-path check keeps an edited
/// index entry from escaping the workspace; the size cap keeps the UI responsive.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_markdown(root: &Path, path: &Path, lang: i18n::Lang) -> Result<String, String> {
    const MAX_MARKDOWN_BYTES: u64 = 512 * 1024;
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(i18n::t(lang, Key::MarkdownReadFailed).into());
    }
    let metadata = std::fs::metadata(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))?;
    if !metadata.is_file() {
        return Err(i18n::t(lang, Key::MarkdownReadFailed).into());
    }
    if metadata.len() > MAX_MARKDOWN_BYTES {
        return Err(i18n::t(lang, Key::MarkdownTooLarge).into());
    }
    std::fs::read_to_string(&canonical)
        .map_err(|error| format!("{}：{error}", i18n::t(lang, Key::MarkdownReadFailed)))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read_markdown(
    _root: &Path,
    _path: &Path,
    lang: i18n::Lang,
) -> Result<String, String> {
    Err(i18n::t(lang, Key::FileTreeUnavailable).into())
}

/// Applies an explicit open state to every folder in `node`. `TreeViewState`
/// keeps explicit states separately from `default_open`, so the two toolbar
/// buttons can override the user's per-folder toggles in one pass.
pub(crate) fn set_all_open(
    node: &file_tree::FileNode,
    state: &mut egui_ltreeview::TreeViewState<String>,
    open: bool,
) {
    for child in &node.children {
        if child.is_dir {
            state.set_openness(child.path.clone(), open);
            set_all_open(child, state, open);
        }
    }
}

/// Renders every level of a scanned [`file_tree::FileNode`] tree. Directories
/// are only rendered when open, so a collapsed subtree costs one row.
pub(crate) fn show_file_tree(
    node: &file_tree::FileNode,
    builder: &mut egui_ltreeview::TreeViewBuilder<'_, String>,
    ctx: &TreeCtx<'_, '_>,
    depth: usize,
) {
    let scale = ctx.art.scale;
    for child in &node.children {
        if child.is_dir {
            let label_text = child.name.clone();
            let row_path = child.path.clone();
            let open = builder.node(
                NodeBuilder::dir(child.path.clone())
                    .label_ui(move |ui| {
                        let response = ui.add(
                            egui::Label::new(label_text.clone())
                                .selectable(false)
                                .truncate(),
                        );
                        ctx.a11y_rows.borrow_mut().push(A11yTreeRow {
                            rect: response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            path: row_path.clone(),
                            label: label_text.clone(),
                            is_dir: true,
                            open: false,
                            depth,
                        });
                    })
                    .default_open(ctx.default_open.opens())
                    .icon(move |ui| {
                        ui.add(ctx.art.widget_image("folder", 16. * scale));
                    }),
            );
            if let Some(row) = ctx.a11y_rows.borrow_mut().last_mut()
                && row.path == child.path
            {
                row.open = open;
            }
            if open {
                show_file_tree(child, builder, ctx, depth + 1);
            }
            // `egui_ltreeview` pushes every directory, open or closed, onto its
            // builder stack. Skipping `close_dir` for a collapsed folder would
            // nest all following siblings inside it (and hide them, because the
            // folder is closed), which looked like the root losing its folders.
            builder.close_dir();
        } else {
            let label_text = child.name.clone();
            let row_path = child.path.clone();
            builder.node(
                NodeBuilder::leaf(child.path.clone())
                    .label_ui(move |ui| {
                        let response = ui.add(
                            egui::Label::new(label_text.clone())
                                .selectable(false)
                                .truncate(),
                        );
                        ctx.rows.borrow_mut().push((
                            response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            row_path.clone(),
                        ));
                        ctx.a11y_rows.borrow_mut().push(A11yTreeRow {
                            rect: response.rect.expand2(Vec2::new(24. * scale, 4.)),
                            path: row_path.clone(),
                            label: label_text.clone(),
                            is_dir: false,
                            open: false,
                            depth,
                        });
                    })
                    .icon(move |ui| {
                        ui.add(ctx.art.widget_image("file", 16. * scale));
                    }),
            );
        }
    }
}

/// Exposes the visible `egui_ltreeview` rows as AccessKit tree items and turns
/// semantic activations (Click / Expand / Collapse / Enter / Space) into
/// actions the caller applies to the real tree state.
pub(crate) fn expose_file_tree_rows(
    ui: &mut egui::Ui,
    tree_id: Id,
    rows: &[A11yTreeRow],
    selected: impl Fn(&str) -> bool,
) -> Vec<FileRowAction> {
    let mut actions = Vec::new();
    for row in rows {
        let id = tree_id.with(("a11y-file", row.path.as_str()));
        let response = ui.interact(row.rect, id, egui::Sense::focusable_noninteractive());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &row.label));
        crate::a11y::describe(&response, &row.path);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_level(row.depth);
            node.set_selected(selected(&row.path));
            node.add_action(egui::accesskit::Action::Click);
            if row.is_dir {
                node.set_expanded(row.open);
                node.add_action(egui::accesskit::Action::Expand);
                node.add_action(egui::accesskit::Action::Collapse);
            }
        });
        let (click, expand, collapse, key_activate) = ui.input(|input| {
            (
                input.has_accesskit_action_request(id, egui::accesskit::Action::Click),
                input.has_accesskit_action_request(id, egui::accesskit::Action::Expand),
                input.has_accesskit_action_request(id, egui::accesskit::Action::Collapse),
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space),
            )
        });
        let activate = click || (response.has_focus() && key_activate);
        if row.is_dir {
            let flip = activate || (expand && !row.open) || (collapse && row.open);
            if flip {
                actions.push(FileRowAction::SetOpen(row.path.clone(), !row.open));
            }
        } else if activate {
            actions.push(FileRowAction::Open(row.path.clone()));
        }
    }
    actions
}
