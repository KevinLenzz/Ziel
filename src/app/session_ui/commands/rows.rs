use super::*;

impl Harness {
    pub(crate) fn workspace_rows(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        workspace: usize,
        node: Option<u64>,
        query: &str,
    ) {
        for index in 0..self.book.sessions.len() {
            let session = &self.book.sessions[index];
            if session.workspace == workspace
                && session.node == node
                && !session.archived
                && session.title.to_lowercase().contains(query)
            {
                let swipe = self.archive_swipe.as_ref().filter(|swipe| {
                    // A workspace-header drag carries every visible session in
                    // that workspace; a node drag carries only that node's
                    // sessions, preserving the hierarchy visually.
                    swipe.affects_session(index)
                        || swipe.affects_workspace(workspace)
                        || node.is_some_and(|id| swipe.affects_node(workspace, id))
                });
                let outcome = workspace_session_row(
                    ui,
                    art,
                    session,
                    &self.conversations[index],
                    self.selected == index,
                    swipe,
                    self.archive_swipe.is_none(),
                );
                if let Some(start) = outcome.swipe_start {
                    self.archive_swipe = Some(crate::ArchiveSwipe {
                        target: crate::ArchiveTarget::Sessions(vec![index]),
                        start,
                        offset: 0.,
                        release: None,
                    });
                }
                if outcome.clicked {
                    self.choose_chat(index, false);
                }
            }
        }
    }

    pub(crate) fn named_workspace_sections(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        query: &str,
    ) {
        let lang = self.book.language;
        for workspace in CHAT_CONTAINER + 1..self.book.workspaces.len() {
            // Archived workspaces keep their data but disappear from the sidebar;
            // restore them in 「更多 → 归档」.
            if self.book.workspaces[workspace].archived {
                continue;
            }
            let mut open = !self.controls.collapsed_workspaces.contains(&workspace);
            // Flat rows: named workspaces, their nodes and their sessions share
            // the group headers' left edge and hover-outline width instead of
            // nesting an indent.
            let title = &self.book.workspaces[workspace].title;
            let tip = format!("在「{title}」中创建会话");
            let swipe = self
                .archive_swipe
                .as_ref()
                .filter(|swipe| swipe.affects_workspace(workspace));
            let action = sidebar_header(
                ui,
                art,
                title,
                &mut open,
                None,
                crate::HeaderCreate {
                    session: &tip,
                    node: Some(i18n::t(lang, Key::CreateNodeHint)),
                    level: 1,
                },
                Some(crate::HeaderArchive {
                    swipe,
                    can_start: self.archive_swipe.is_none(),
                }),
            );
            if let Some(start) = action.swipe_start {
                self.archive_swipe = Some(crate::ArchiveSwipe {
                    target: crate::ArchiveTarget::Workspace(workspace),
                    start,
                    offset: 0.,
                    release: None,
                });
            }
            if action.create {
                self.open_new_session(workspace);
            }
            if action.create_node {
                self.open_new_node(workspace);
            }
            if open {
                let nodes = self.book.workspaces[workspace].nodes.clone();
                for node in nodes {
                    // Archived nodes keep their sessions and collapse state but
                    // leave the sidebar until restored from 「更多 → 归档」.
                    if self.book.is_node_archived(node.id) {
                        continue;
                    }
                    let has_match = !query.is_empty()
                        && self.book.sessions.iter().any(|session| {
                            session.workspace == workspace
                                && session.node == Some(node.id)
                                && !session.archived
                                && session.title.to_lowercase().contains(query)
                        });
                    if !query.is_empty() && !node.title.to_lowercase().contains(query) && !has_match
                    {
                        continue;
                    }
                    let mut node_open = !self.controls.collapsed_nodes.contains(&node.id);
                    let node_tip =
                        format!("{} · {}", i18n::t(lang, Key::CreateNodeHint), node.title);
                    let swipe = self.archive_swipe.as_ref().filter(|swipe| {
                        swipe.affects_workspace(workspace) || swipe.affects_node(workspace, node.id)
                    });
                    let outcome = crate::node_row(
                        ui,
                        art,
                        &node,
                        &mut node_open,
                        lang,
                        &node_tip,
                        crate::NodeArchive {
                            swipe,
                            can_start: self.archive_swipe.is_none(),
                        },
                    );
                    if let Some(start) = outcome.swipe_start {
                        self.archive_swipe = Some(crate::ArchiveSwipe {
                            target: crate::ArchiveTarget::Node {
                                workspace,
                                node: node.id,
                            },
                            start,
                            offset: 0.,
                            release: None,
                        });
                    }
                    if outcome.create {
                        self.open_new_session_in_node(workspace, node.id);
                    }
                    if node_open {
                        self.controls.collapsed_nodes.remove(&node.id);
                        self.workspace_rows(ui, art, workspace, Some(node.id), query);
                    } else {
                        self.controls.collapsed_nodes.insert(node.id);
                    }
                }
                // Sessions created directly on the workspace stay directly under
                // its header, after the node groups; they never gain Git tools.
                self.workspace_rows(ui, art, workspace, None, query);
            }
            if open {
                self.controls.collapsed_workspaces.remove(&workspace);
            } else {
                self.controls.collapsed_workspaces.insert(workspace);
            }
        }
    }
}
