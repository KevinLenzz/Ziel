//! Per-session dock layout persistence and restoration.
//!
//! The dock tree is captured after every layout change (with a short debounce
//! while the user drags a separator) and stored in `Book.layouts`, keyed by the
//! session's root thread. Switching sessions saves the current dock and loads
//! the target session's dock; terminal runtime state is per dock, so switching
//! releases PTYs and browser pages rather than leaking them across sessions.
//!
//! Restoration is validated: the layout must contain exactly one conversation
//! tab; tabs whose document/provider no longer exists are dropped; file paths
//! are stored relative to the session's workspace root and re-read on demand.

use std::path::{Component, Path, PathBuf};

use eframe::egui;

use crate::{
    Harness, PaneContent,
    adapter_editor::AdapterScript,
    layout::{AdapterKind, GuideKind, StoredView},
    prompts::Prompt,
};

impl Harness {
    pub(crate) fn layout_key(&self, index: usize) -> Option<u64> {
        self.book.sessions.get(index)?.threads.first().map(|t| t.id)
    }

    /// Saves the current dock for `selected` before another session replaces it.
    pub(crate) fn save_active_layout(&mut self) {
        let index = self.selected;
        let Some(key) = self.layout_key(index) else {
            return;
        };
        let Some(snapshot) = self
            .panes
            .snapshot(|content| self.encode_view(index, content))
        else {
            return;
        };
        if self.book.layouts.get(&key) == Some(&snapshot) {
            return;
        }
        self.book.layouts.insert(key, snapshot);
        self.layout_dirty = None;
        self.persist_state_only();
    }

    /// Replaces the dock with the saved layout for `index`, or the default
    /// single conversation pane when nothing usable is stored.
    pub(crate) fn load_layout_for(&mut self, index: usize) {
        let Some(key) = self.layout_key(index) else {
            self.panes = crate::panes::PaneTree::conversation();
            return;
        };
        let Some(mut layout) = self.book.layouts.get(&key).cloned() else {
            self.panes = crate::panes::PaneTree::conversation();
            return;
        };
        if !layout.retain(|view| self.view_available(index, view)) {
            self.panes = crate::panes::PaneTree::conversation();
            return;
        }
        match crate::panes::PaneTree::restore(&layout, |view| self.decode_view(index, view)) {
            Some(tree) => self.panes = tree,
            None => self.panes = crate::panes::PaneTree::conversation(),
        }
        self.pending_view = None;
        self.focus_prompt_editor = None;
    }

    /// PTYs, connection drafts and browser pages belong to one physical dock.
    /// Buffers keyed by file/prompt/adapter identity intentionally survive.
    pub(crate) fn release_dock_runtimes(&mut self) {
        for id in self.panes.tab_ids() {
            self.terminals.remove(&id);
            self.terminal_drafts.remove(&id);
            self.browsers.remove(&id);
            if self.terminal_settings == Some(id) {
                self.terminal_settings = None;
            }
            if matches!(self.terminal_context_click, Some((clicked, _)) if clicked == id) {
                self.terminal_context_click = None;
                self.terminal_menu_fresh = false;
            }
        }
    }

    /// Mirrors dock mutations into the Book. Writes are deferred while a
    /// pointer drag is in progress so separator resizing cannot hammer the
    /// metadata file with one save per frame.
    pub(crate) fn sync_layout(&mut self, ctx: &egui::Context) {
        let index = self.selected;
        let Some(key) = self.layout_key(index) else {
            return;
        };
        let Some(snapshot) = self
            .panes
            .snapshot(|content| self.encode_view(index, content))
        else {
            return;
        };
        if self.book.layouts.get(&key) == Some(&snapshot) {
            return;
        }
        self.book.layouts.insert(key, snapshot);
        let now = ctx.input(|input| input.time);
        if ctx.input(|input| input.pointer.any_down()) {
            self.layout_dirty = Some(now);
        } else {
            self.layout_dirty = None;
            self.persist_state_only();
        }
    }

    /// Persists a layout change once dragging has stopped. Called every frame
    /// (not just while the dock is visible) so a deferred write still lands when
    /// the user drags a separator and immediately opens 「更多」.
    pub(crate) fn flush_layout(&mut self, ctx: &egui::Context) {
        let Some(since) = self.layout_dirty else {
            return;
        };
        if ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let now = ctx.input(|input| input.time);
        let elapsed = now - since;
        if elapsed >= 0.35 {
            self.layout_dirty = None;
            self.persist_state_only();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.35 - elapsed));
        }
    }

    fn encode_view(&self, index: usize, content: &PaneContent) -> Option<StoredView> {
        Some(match content {
            PaneContent::Conversation => StoredView::Conversation,
            PaneContent::Diff => StoredView::Diff,
            PaneContent::Usage => StoredView::Usage,
            PaneContent::Terminal => StoredView::Terminal,
            PaneContent::Files => StoredView::Files,
            PaneContent::Browser => StoredView::Browser,
            PaneContent::Markdown(path) => StoredView::Markdown {
                path: self.layout_relative(index, path)?,
            },
            PaneContent::Editor(path) => StoredView::Editor {
                path: self.layout_relative(index, path)?,
            },
            PaneContent::AdapterScript(script) => {
                let (kind, id) = adapter_parts(*script);
                script.source(&self.book)?;
                StoredView::Adapter { kind, id }
            }
            PaneContent::PromptEditor(prompt) => StoredView::Prompt {
                id: prompt.id().to_owned(),
            },
            PaneContent::WebGuide => StoredView::Guide {
                guide: GuideKind::Web,
            },
            PaneContent::VoiceGuide => StoredView::Guide {
                guide: GuideKind::Voice,
            },
            PaneContent::ImageGuide => StoredView::Guide {
                guide: GuideKind::Image,
            },
            PaneContent::DocGuide => StoredView::Guide {
                guide: GuideKind::Document,
            },
        })
    }

    /// Structural checks only; actual file/provider reads happen in
    /// [`Self::decode_view`], where a failure drops just that tab.
    fn view_available(&self, index: usize, view: &StoredView) -> bool {
        match view {
            StoredView::Markdown { path } => {
                crate::is_markdown(path) && self.layout_file(index, path).is_some()
            }
            StoredView::Editor { path } => {
                !crate::is_markdown(path) && self.layout_file(index, path).is_some()
            }
            StoredView::Adapter { kind, id } => adapter_script(*kind, *id)
                .and_then(|script| script.source(&self.book))
                .is_some(),
            StoredView::Prompt { id } => Prompt::ALL.iter().any(|prompt| prompt.id() == id),
            StoredView::Diff => self.book.is_repo_session(index),
            StoredView::Guide { guide } => !matches!(guide, GuideKind::Unknown),
            StoredView::Conversation
            | StoredView::Usage
            | StoredView::Terminal
            | StoredView::Files
            | StoredView::Browser => true,
            // A tag from a newer build: keep the session store readable but
            // never recreate a view this build does not understand.
            StoredView::Unknown => false,
        }
    }

    fn decode_view(&mut self, index: usize, view: &StoredView) -> Option<PaneContent> {
        let lang = self.book.language;
        Some(match view {
            StoredView::Conversation => PaneContent::Conversation,
            StoredView::Diff => PaneContent::Diff,
            StoredView::Usage => PaneContent::Usage,
            StoredView::Terminal => PaneContent::Terminal,
            StoredView::Files => PaneContent::Files,
            StoredView::Browser => PaneContent::Browser,
            StoredView::Markdown { path } => {
                let (root, full) = self.layout_file(index, path)?;
                let text = crate::read_markdown(&root, &full, lang).ok()?;
                self.markdown_docs.insert(full.clone(), Ok(text));
                PaneContent::Markdown(full)
            }
            StoredView::Editor { path } => {
                let (root, full) = self.layout_file(index, path)?;
                let doc = crate::editor::read(&root, &full, lang).ok()?;
                self.editor_docs.insert(full.clone(), Ok(doc));
                PaneContent::Editor(full)
            }
            StoredView::Adapter { kind, id } => {
                let script = adapter_script(*kind, *id)?;
                let saved = script.source(&self.book)?.1.to_owned();
                self.script_docs.entry(script).or_insert_with(|| {
                    crate::editor::EditorDoc::new(Path::new("adapter.rhai"), saved)
                });
                PaneContent::AdapterScript(script)
            }
            StoredView::Prompt { id } => {
                PaneContent::PromptEditor(*Prompt::ALL.iter().find(|prompt| prompt.id() == id)?)
            }
            StoredView::Guide { guide } => match guide {
                GuideKind::Web => PaneContent::WebGuide,
                GuideKind::Voice => PaneContent::VoiceGuide,
                GuideKind::Image => PaneContent::ImageGuide,
                GuideKind::Document => PaneContent::DocGuide,
                GuideKind::Unknown => return None,
            },
            StoredView::Unknown => return None,
        })
    }

    /// Workspace-relative form of an open document, or `None` when it lives
    /// outside the session's root (such a tab is never restored).
    fn layout_relative(&self, index: usize, path: &Path) -> Option<String> {
        let root = self.workspace_root(index)?;
        let relative = path.strip_prefix(&root).ok()?;
        relative.components().next()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    /// Resolves a stored relative path and rejects anything that could escape
    /// the workspace (absolute paths, `..`, prefixes or backslashes).
    fn layout_file(&self, index: usize, relative: &str) -> Option<(PathBuf, PathBuf)> {
        let relative = relative.trim();
        if relative.is_empty() || relative.contains('\\') {
            return None;
        }
        let path = Path::new(relative);
        if path.is_absolute()
            || !path
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let root = self.workspace_root(index)?;
        let full = root.join(path);
        full.starts_with(&root).then_some((root, full))
    }
}

fn adapter_parts(script: AdapterScript) -> (AdapterKind, u64) {
    match script {
        AdapterScript::Web(id) => (AdapterKind::Web, id),
        AdapterScript::Voice(id) => (AdapterKind::Voice, id),
        AdapterScript::Image(id) => (AdapterKind::Image, id),
        AdapterScript::Document(id) => (AdapterKind::Document, id),
    }
}

fn adapter_script(kind: AdapterKind, id: u64) -> Option<AdapterScript> {
    Some(match kind {
        AdapterKind::Web => AdapterScript::Web(id),
        AdapterKind::Voice => AdapterScript::Voice(id),
        AdapterKind::Image => AdapterScript::Image(id),
        AdapterKind::Document => AdapterScript::Document(id),
        AdapterKind::Unknown => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config_file::ConfigIo, panes::Direction, session_store};

    fn bounds() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 700.))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn browser_tabs_restore_without_reusing_live_state() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let first = app.selected;
        let second = if first == 0 { 1 } else { 0 };
        let browser = app.panes.open_tab_at(PaneContent::Browser, None).unwrap();
        let other = app.panes.open_tab_at(PaneContent::Browser, None).unwrap();
        app.browsers.insert(browser, Default::default());
        app.browsers.insert(other, Default::default());

        app.close_pane_tab(other).unwrap();
        assert!(app.browsers.contains_key(&browser));
        assert!(!app.browsers.contains_key(&other));

        app.select_session(second);
        assert!(app.browsers.is_empty());
        assert!(app.panes.find_view(&PaneContent::Browser).is_none());
        app.select_session(first);
        assert_eq!(app.panes.content_of(browser), Some(PaneContent::Browser));
        assert!(app.browsers.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_session_keeps_its_own_dock_arrangement() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let first = 3;
        let second = 0;
        app.select_session(first);
        app.panes.record_focus(bounds(), egui::Pos2::ZERO, 1.);
        assert!(
            app.panes
                .split_focused(Direction::Right, PaneContent::Files, bounds())
        );
        app.save_active_layout();
        let first_key = app.layout_key(first).unwrap();
        assert!(app.book.layouts.contains_key(&first_key));

        app.select_session(second);
        app.panes.record_focus(bounds(), egui::Pos2::ZERO, 1.);
        assert!(
            app.panes
                .split_focused(Direction::Down, PaneContent::Terminal, bounds())
        );
        let terminal_tab = app.panes.focused_id().unwrap();
        app.terminal_drafts
            .insert(terminal_tab, crate::terminal::Draft::default());
        app.save_active_layout();
        let second_key = app.layout_key(second).unwrap();
        assert!(app.book.layouts.contains_key(&second_key));
        assert_ne!(first_key, second_key);

        // Leaving a session closes its PTYs/drafts but never touches the other.
        app.select_session(first);
        assert!(!app.terminal_drafts.contains_key(&terminal_tab));
        assert_eq!(app.panes.tab_count(), 2);
        assert!(
            app.panes
                .tab_ids()
                .into_iter()
                .any(|id| app.panes.content_of(id) == Some(PaneContent::Files))
        );
        assert!(app.book.layouts.contains_key(&second_key));

        app.select_session(second);
        assert_eq!(app.panes.tab_count(), 2);
        assert!(
            app.panes
                .tab_ids()
                .into_iter()
                .any(|id| app.panes.content_of(id) == Some(PaneContent::Terminal))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_restart_restores_the_last_sessions_layout_from_metadata() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let selected = app.selected;
        app.panes.record_focus(bounds(), egui::Pos2::ZERO, 1.);
        let main = app.panes.focused_id().unwrap();
        assert!(
            app.panes
                .split_focused(Direction::Right, PaneContent::Usage, bounds())
        );
        let usage = app.panes.focused_id().unwrap();
        assert!(app.panes.focus(main));
        app.save_active_layout();
        app.persist_sessions();

        let metadata = app.store.load_metadata().unwrap().unwrap();
        let mut store = session_store::memory();
        store.save_metadata(&metadata).unwrap();
        let restarted = Harness::with_store(&ctx, Ok(store), ConfigIo::memory());
        assert_eq!(restarted.selected, selected);
        assert_eq!(restarted.panes.tab_count(), 2);
        assert_eq!(restarted.panes.layout().len(), 2);
        assert_eq!(restarted.panes.focused_id(), Some(main));
        assert!(
            restarted
                .panes
                .tab_ids()
                .into_iter()
                .any(|id| restarted.panes.content_of(id) == Some(PaneContent::Usage))
        );
        let _ = usage;
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_saved_tabs_fall_back_without_losing_the_conversation() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let index = app.selected;
        let key = app.layout_key(index).unwrap();
        app.book.layouts.insert(
            key,
            crate::layout::DockLayout {
                version: crate::layout::VERSION,
                root: Some(crate::layout::LayoutNode::Split {
                    vertical: false,
                    fraction: 0.5,
                    first: Box::new(crate::layout::LayoutNode::Leaf {
                        tabs: vec![crate::layout::LayoutTab {
                            id: 1,
                            view: StoredView::Conversation,
                        }],
                        active: 0,
                    }),
                    second: Box::new(crate::layout::LayoutNode::Leaf {
                        tabs: vec![
                            crate::layout::LayoutTab {
                                id: 2,
                                view: StoredView::Markdown {
                                    path: "../outside.md".into(),
                                },
                            },
                            crate::layout::LayoutTab {
                                id: 3,
                                view: StoredView::Prompt {
                                    id: "no-such-prompt".into(),
                                },
                            },
                        ],
                        active: 0,
                    }),
                }),
                focused: Some(2),
            },
        );
        app.load_layout_for(index);
        assert_eq!(app.panes.tab_count(), 1);
        assert!(app.panes.content_of(1).is_some_and(|c| c.is_conversation()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn deleting_a_session_drops_its_saved_layout() {
        let ctx = egui::Context::default();
        let mut app = Harness::new(&ctx);
        let index = 0;
        app.select_session(index);
        let key = app.layout_key(index).unwrap();
        app.save_active_layout();
        assert!(app.book.layouts.contains_key(&key));
        app.book.delete_session(index, &mut *app.store).unwrap();
        assert!(!app.book.layouts.contains_key(&key));
    }
}
