//! Pane layout backed by [`egui_dock`].
//!
//! The app still thinks in terms of *panes* (physical splits) and *views* (what a pane
//! shows). [`egui_dock::DockState`] owns the split tree, tabs, drag-resizing and focus;
//! this module is the thin adapter the rest of the UI talks to:
//!
//! - each tab is a [`Pane`] carrying a stable `id` and the [`PaneContent`] it renders,
//! - the terminal map is keyed by that id, so a closed terminal tab can release its PTY,
//! - the conversation tab is the root and cannot be closed,
//! - [`PaneTree::split_focused`] splits the focused leaf in one of four directions and
//!   focuses the freshly created pane (tmux/VS Code convention).
//!
//! The split tree itself (n-ary same-axis lists, independent borders, minimum sizes,
//! drag and double-click distribution) is egui_dock's mature implementation; we do not
//! reinvent it here.

use std::path::PathBuf;

use eframe::egui::{CursorIcon, Pos2, Rect};

use egui_dock::{
    DockState, Node, NodeIndex, NodePath, Split as DockSplit, SurfaceIndex, TabIndex, TabInsert,
    TabPath, Tree,
};

use crate::layout::{DockLayout, LayoutNode, LayoutTab, StoredView, VERSION};

/// Smallest logical extent a pane may keep when deciding whether a split still fits.
pub(crate) const MIN_PANE: f32 = 180.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }
}

fn dock_split(direction: Direction) -> DockSplit {
    match direction {
        Direction::Left => DockSplit::Left,
        Direction::Right => DockSplit::Right,
        Direction::Up => DockSplit::Above,
        Direction::Down => DockSplit::Below,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PaneContent {
    Conversation,
    Diff,
    Usage,
    Terminal,
    Files,
    Browser,
    /// A read-only Markdown document opened from the file tree.
    Markdown(PathBuf),
    /// An editable text/code file opened from the file tree.
    Editor(PathBuf),
    /// Any Book-backed Rhai adapter opened from provider settings.
    AdapterScript(crate::adapter_editor::AdapterScript),
    /// A built-in prompt override opened by the user from More.
    PromptEditor(crate::prompts::Prompt),
    /// Built-in authoring guide for web adapters.
    WebGuide,
    /// Built-in authoring guide for speech adapters.
    VoiceGuide,
    /// Built-in authoring guide for image-recognition adapters.
    ImageGuide,
    /// Built-in authoring guide for document-parser adapters.
    DocGuide,
}

impl PaneContent {
    /// The conversation tab anchors the dock and can never be closed.
    pub(crate) fn is_conversation(&self) -> bool {
        matches!(self, Self::Conversation)
    }

    /// Documentation panes are meant to be read: a half-width split clips
    /// their tables and code. They join the focused pane as a full-width tab
    /// instead, while editable scripts and files keep the split behavior.
    pub(crate) fn opens_full_width(&self) -> bool {
        matches!(
            self,
            Self::WebGuide | Self::VoiceGuide | Self::ImageGuide | Self::DocGuide
        )
    }

    /// Identity-scoped views address one specific document/prompt/adapter, so
    /// reopening the same identity focuses its tab instead of duplicating it.
    /// Type-scoped views (terminal, files, browser, diff, usage) may be opened any
    /// number of times; the only unique pane is the conversation.
    pub(crate) fn reuses_existing_tab(&self) -> bool {
        matches!(
            self,
            Self::Markdown(_)
                | Self::Editor(_)
                | Self::AdapterScript(_)
                | Self::PromptEditor(_)
                | Self::WebGuide
                | Self::VoiceGuide
                | Self::ImageGuide
                | Self::DocGuide
        )
    }
}

/// One egui_dock tab: a view plus the stable id used to key per-pane state (terminals).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pane {
    pub id: u64,
    pub content: PaneContent,
}

pub(crate) struct PaneTree {
    dock: DockState<Pane>,
    next_id: u64,
    /// Last focused pane body in logical coordinates, used to reject splits that would
    /// shrink a pane below [`MIN_PANE`]. Refreshed every frame from the real dock layout.
    focused_logical: Option<Rect>,
    /// Last rendered viewport of every leaf in logical coordinates, keyed by node
    /// path. The pane-perception report uses this to describe where each tab sits.
    leaf_rects: Vec<(NodePath, Rect)>,
}

/// One tab in a physical pane, as reported to the pane-perception kernel.
pub(crate) struct PaneTabSummary {
    pub id: u64,
    pub content: PaneContent,
    pub active: bool,
}

/// One physical split (leaf node) and the tabs it contains.
pub(crate) struct PaneLeafSummary {
    pub rect: Option<Rect>,
    pub tabs: Vec<PaneTabSummary>,
    pub focused: bool,
}

impl PaneTree {
    /// Default: a single, full-area conversation pane that cannot be closed.
    pub fn conversation() -> Self {
        let mut dock = DockState::new(vec![Pane {
            id: 1,
            content: PaneContent::Conversation,
        }]);
        dock.set_focused_node_and_surface(NodePath::new(SurfaceIndex::main(), NodeIndex::root()));
        Self {
            dock,
            next_id: 2,
            focused_logical: None,
            leaf_rects: Vec::new(),
        }
    }

    /// Takes the dock out for rendering. The layer that draws it cannot also hold a
    /// mutable borrow of the owning `Harness`, so the dock is swapped out for an empty
    /// one and restored right after. Callers must pair this with [`PaneTree::put_dock`].
    pub fn take_dock(&mut self) -> DockState<Pane> {
        std::mem::replace(&mut self.dock, DockState::new(Vec::new()))
    }

    pub fn put_dock(&mut self, dock: DockState<Pane>) {
        self.dock = dock;
    }

    /// Every tab id currently in the dock, used to release per-tab runtime
    /// state when the session (and therefore the dock) changes.
    pub fn tab_ids(&self) -> Vec<u64> {
        self.dock.iter_all_tabs().map(|(_, pane)| pane.id).collect()
    }

    /// Captures this dock for the active session. Views the caller cannot
    /// encode (a file outside the workspace, a removed adapter) are omitted.
    pub fn snapshot(
        &self,
        encode: impl Fn(&PaneContent) -> Option<StoredView>,
    ) -> Option<DockLayout> {
        let tree = self.dock.main_surface();
        Some(DockLayout {
            version: VERSION,
            root: Some(snapshot_node(tree, NodeIndex::root(), &encode)?),
            focused: self.focused_id(),
        })
    }

    /// Rebuilds a dock from a validated snapshot. Empty leaves and tabs whose
    /// content cannot be decoded are dropped; a layout without exactly one
    /// conversation is rejected so the main pane can never disappear.
    pub fn restore(
        layout: &DockLayout,
        mut decode: impl FnMut(&StoredView) -> Option<PaneContent>,
    ) -> Option<Self> {
        let resolved = resolve_node(layout.root.as_ref()?, &mut decode)?;
        if conversation_count(&resolved) != 1 {
            return None;
        }
        let active = active_tab_ids(&resolved);
        let mut dock = DockState::new(leftmost_tabs(&resolved));
        build(&mut dock, resolved, NodeIndex::root());
        for node in dock.main_surface_mut().iter_mut() {
            if let Node::Leaf(leaf) = node
                && let Some(index) = leaf.tabs.iter().position(|pane| active.contains(&pane.id))
            {
                leaf.active = TabIndex(index);
            }
        }
        let focused = layout
            .focused
            .and_then(|id| dock.iter_all_tabs().find(|(_, pane)| pane.id == id))
            .map(|(path, _)| path);
        if let Some(path) = focused {
            let _ = dock.set_active_tab(path);
            dock.set_focused_node_and_surface(path.node_path());
        }
        let next_id = dock
            .iter_all_tabs()
            .map(|(_, pane)| pane.id + 1)
            .max()
            .unwrap_or(2);
        Some(Self {
            dock,
            next_id,
            focused_logical: None,
            leaf_rects: Vec::new(),
        })
    }

    /// Records the focused pane body so the next split can respect [`MIN_PANE`].
    pub fn record_focus(&mut self, rect: Rect, origin: Pos2, scale: f32) {
        if rect.width() <= 0. || rect.height() <= 0. {
            return;
        }
        let min = (rect.min - origin) / scale;
        self.focused_logical = Some(Rect::from_min_size(
            Pos2::new(min.x, min.y),
            rect.size() / scale,
        ));
    }

    pub fn content_of(&self, id: u64) -> Option<PaneContent> {
        self.dock
            .iter_all_tabs()
            .find(|(_, pane)| pane.id == id)
            .map(|(_, pane)| pane.content.clone())
    }

    /// The first tab currently showing `content`. Used for identity-scoped
    /// views (focus their existing tab) and for cache release (a buffer stays
    /// while any duplicate tab still shows it).
    pub fn find_view(&self, content: &PaneContent) -> Option<u64> {
        self.dock
            .iter_all_tabs()
            .find(|(_, pane)| &pane.content == content)
            .map(|(_, pane)| pane.id)
    }

    /// Every physical pane with its tabs and last known logical rectangle.
    pub fn layout(&self) -> Vec<PaneLeafSummary> {
        let focused = self.dock.focused_leaf();
        self.dock
            .iter_leaves()
            .map(|(path, leaf)| PaneLeafSummary {
                rect: self
                    .leaf_rects
                    .iter()
                    .find(|(recorded, _)| *recorded == path)
                    .map(|(_, rect)| *rect),
                tabs: leaf
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|(index, tab)| PaneTabSummary {
                        id: tab.id,
                        content: tab.content.clone(),
                        active: index == leaf.active.0,
                    })
                    .collect(),
                focused: focused == Some(path),
            })
            .collect()
    }

    /// Refreshes [`PaneTree::layout`] rectangles from the dock's rendered
    /// viewports. Called after the dock draws; before the first frame there is
    /// no geometry, and the control report says so instead of guessing.
    pub fn record_layout(&mut self, origin: Pos2, scale: f32) {
        self.leaf_rects.clear();
        if scale <= 0. {
            return;
        }
        for (path, leaf) in self.dock.iter_leaves() {
            let rect = leaf.viewport;
            if rect.width() <= 0. || rect.height() <= 0. {
                continue;
            }
            let min = (rect.min - origin) / scale;
            self.leaf_rects.push((
                path,
                Rect::from_min_size(Pos2::new(min.x, min.y), rect.size() / scale),
            ));
        }
    }

    /// Makes `id` the active tab of its leaf and focuses that leaf.
    pub fn focus(&mut self, id: u64) -> bool {
        let Some(path) = self.path_of(id) else {
            return false;
        };
        let _ = self.dock.set_active_tab(path);
        self.dock.set_focused_node_and_surface(path.node_path());
        true
    }

    /// Replaces a tab's view in place. The conversation tab is anchored and
    /// cannot be replaced, which keeps the main pane from disappearing.
    pub fn replace_content(&mut self, id: u64, content: PaneContent) -> bool {
        for (_, pane) in self.dock.iter_all_tabs_mut() {
            if pane.id == id {
                if pane.content.is_conversation() {
                    return false;
                }
                pane.content = content;
                return true;
            }
        }
        false
    }

    /// Opens `content` as a new tab in the leaf containing `target` (or the
    /// focused leaf). Unlike [`PaneTree::show_view`] it never splits; callers
    /// that want a new physical pane use [`PaneTree::split_at`].
    pub fn open_tab_at(
        &mut self,
        content: PaneContent,
        target: Option<u64>,
    ) -> Result<u64, String> {
        let node = self
            .target_node(target)
            .ok_or_else(|| "目标 pane 不存在".to_owned())?;
        let id = self.next_id;
        self.dock[node].append_tab(Pane { id, content });
        self.next_id += 1;
        let path = self
            .dock
            .find_tab_from(|pane| pane.id == id)
            .ok_or_else(|| "无法定位刚创建的标签页".to_owned())?;
        let _ = self.dock.set_active_tab(path);
        self.dock.set_focused_node_and_surface(path.node_path());
        Ok(id)
    }

    /// Splits the leaf containing `target` (or the focused leaf) and shows
    /// `content` in the fresh pane. Refuses when the target would become smaller
    /// than [`MIN_PANE`], leaving the dock unchanged.
    pub fn split_at(
        &mut self,
        content: PaneContent,
        target: Option<u64>,
        direction: Direction,
        bounds: Rect,
    ) -> Result<u64, String> {
        let node = self
            .target_node(target)
            .ok_or_else(|| "目标 pane 不存在".to_owned())?;
        let extent = self
            .leaf_rects
            .iter()
            .find(|(recorded, _)| *recorded == node)
            .map(|(_, rect)| match direction.axis() {
                Axis::Horizontal => rect.width(),
                Axis::Vertical => rect.height(),
            })
            .unwrap_or(match direction.axis() {
                Axis::Horizontal => bounds.width(),
                Axis::Vertical => bounds.height(),
            });
        if extent < MIN_PANE * 2. {
            return Err("目标 pane 太小，无法再分屏；可以改为标签页或先缩放相邻 pane".into());
        }
        let id = self.next_id;
        let pane = Pane { id, content };
        let parent = node.node;
        let [_, fresh] = {
            let surface = self.dock.main_surface_mut();
            match direction {
                Direction::Left => surface.split_left(parent, 0.5, vec![pane]),
                Direction::Right => surface.split_right(parent, 0.5, vec![pane]),
                Direction::Up => surface.split_above(parent, 0.5, vec![pane]),
                Direction::Down => surface.split_below(parent, 0.5, vec![pane]),
            }
        };
        self.next_id += 1;
        self.dock
            .set_focused_node_and_surface(NodePath::new(SurfaceIndex::main(), fresh));
        Ok(id)
    }

    /// Moves a tab to another leaf. `direction = None` appends it as a tab;
    /// otherwise the destination leaf is split and the tab becomes its own
    /// pane. Moving the conversation tab is rejected so its pane always exists.
    pub fn move_tab_to(
        &mut self,
        id: u64,
        target: u64,
        direction: Option<Direction>,
    ) -> Result<(), String> {
        if id == target {
            return Err("源标签页与目标标签页相同".into());
        }
        let Some(source) = self.path_of(id) else {
            return Err("源 pane 不存在".into());
        };
        let Some(destination) = self.path_of(target) else {
            return Err("目标 pane 不存在".into());
        };
        if self
            .content_of(id)
            .is_some_and(|content| content.is_conversation())
        {
            return Err("主对话 pane 受保护，不能被移动或删除".into());
        }
        if direction.is_some() && source.node_path() == destination.node_path() {
            return Err("同一物理 pane 内不能按分屏移动；可省略 direction 作为标签页排序".into());
        }
        let insert = match direction {
            Some(direction) => TabInsert::Split(dock_split(direction)),
            None => TabInsert::Append,
        };
        self.dock
            .move_tab(source, (destination.node_path(), insert));
        if let Some(path) = self.dock.find_tab_from(|pane| pane.id == id) {
            let _ = self.dock.set_active_tab(path);
            self.dock.set_focused_node_and_surface(path.node_path());
        }
        Ok(())
    }

    fn path_of(&self, id: u64) -> Option<TabPath> {
        self.dock
            .iter_all_tabs()
            .find(|(_, pane)| pane.id == id)
            .map(|(path, _)| path)
    }

    fn target_node(&self, target: Option<u64>) -> Option<NodePath> {
        match target {
            Some(id) => self.path_of(id).map(|path| path.node_path()),
            None => self.dock.focused_leaf(),
        }
    }

    pub fn can_close(&self, id: u64) -> bool {
        matches!(self.content_of(id), Some(content) if !content.is_conversation())
    }

    /// Removes the pane with `id`. The conversation pane can never be closed.
    pub fn close(&mut self, id: u64) -> bool {
        if !self.can_close(id) {
            return false;
        }
        let Some(path) = self
            .dock
            .iter_all_tabs()
            .find(|(_, pane)| pane.id == id)
            .map(|(path, _)| path)
        else {
            return false;
        };
        self.dock.remove_tab(path).is_some()
    }

    /// Removes a view whose backing item was deleted, even if its tab is inactive.
    pub(crate) fn close_view(&mut self, content: &PaneContent) {
        if !content.is_conversation()
            && let Some(path) = self.dock.find_tab_from(|pane| &pane.content == content)
        {
            self.dock.remove_tab(path);
        }
    }

    #[cfg(test)]
    pub fn tab_count(&self) -> usize {
        self.dock.iter_all_tabs().count()
    }

    #[cfg(test)]
    pub fn surface_count(&self) -> usize {
        self.dock.surfaces_count()
    }

    pub fn focused_id(&self) -> Option<u64> {
        let path = self.dock.focused_leaf()?;
        let leaf = self.dock[path].get_leaf()?;
        leaf.tabs.get(leaf.active.0).map(|pane| pane.id)
    }

    /// OS resize cursor when the pointer is on a separator between two panes. egui_dock
    /// handles the drag itself but does not pick a cursor, and the app spec wants the
    /// column/row resize arrows rather than the default pointer.
    pub fn resize_cursor(&self, pointer: Pos2, scale: f32) -> Option<CursorIcon> {
        let mut paths: Vec<NodePath> = self
            .dock
            .iter_all_tabs()
            .map(|(path, _)| path.node_path())
            .collect();
        paths.sort_by_key(|path| (path.surface.0, path.node.0));
        paths.dedup();
        let rects: Vec<Rect> = paths
            .iter()
            .filter_map(|path| self.dock[*path].get_leaf().map(|leaf| leaf.viewport))
            .filter(|rect| rect.width() > 0. && rect.height() > 0.)
            .collect();
        let tolerance = 5. * scale;
        let max_gap = 12. * scale;
        for left in &rects {
            for right in &rects {
                if (right.left() - left.right()).abs() <= max_gap {
                    let seam = (left.right() + right.left()) / 2.;
                    if pointer.y >= left.top().max(right.top())
                        && pointer.y <= left.bottom().min(right.bottom())
                        && (pointer.x - seam).abs() <= tolerance
                    {
                        return Some(CursorIcon::ResizeColumn);
                    }
                }
                if (right.top() - left.bottom()).abs() <= max_gap {
                    let seam = (left.bottom() + right.top()) / 2.;
                    if pointer.x >= left.left().max(right.left())
                        && pointer.x <= left.right().min(right.right())
                        && (pointer.y - seam).abs() <= tolerance
                    {
                        return Some(CursorIcon::ResizeRow);
                    }
                }
            }
        }
        None
    }

    /// Splits the focused pane in `direction`, showing `content` in the new pane, and
    /// moves focus to it. Returns `false` when the focused pane is too small to split.
    pub fn split_focused(
        &mut self,
        direction: Direction,
        content: PaneContent,
        bounds: Rect,
    ) -> bool {
        let extent = match direction.axis() {
            Axis::Horizontal => self.focused_logical.map_or(bounds.width(), |r| r.width()),
            Axis::Vertical => self.focused_logical.map_or(bounds.height(), |r| r.height()),
        };
        if extent < MIN_PANE * 2. {
            return false;
        }
        let parent = self
            .dock
            .focused_leaf()
            .map(|path| path.node)
            .unwrap_or(NodeIndex::root());
        let pane = Pane {
            id: self.next_id,
            content,
        };
        let [_, fresh] = {
            let surface = self.dock.main_surface_mut();
            match direction {
                Direction::Left => surface.split_left(parent, 0.5, vec![pane]),
                Direction::Right => surface.split_right(parent, 0.5, vec![pane]),
                Direction::Up => surface.split_above(parent, 0.5, vec![pane]),
                Direction::Down => surface.split_below(parent, 0.5, vec![pane]),
            }
        };
        self.next_id += 1;
        self.dock
            .set_focused_node_and_surface(NodePath::new(SurfaceIndex::main(), fresh));
        true
    }

    /// Shows `content`. Identity-scoped views reuse their open tab; type views
    /// (terminal/files/diff/usage) always create another pane. A fresh view
    /// prefers a left/right split, then up/down, and finally joins the focused
    /// pane as a tab when neither axis has room for two panes.
    pub fn show_view(&mut self, content: PaneContent, bounds: Rect) -> bool {
        if content.reuses_existing_tab()
            && let Some(path) = self.dock.find_tab_from(|pane| pane.content == content)
        {
            let _ = self.dock.set_active_tab(path);
            self.dock
                .set_focused_node_and_surface(NodePath::new(path.surface, path.node));
            return true;
        }
        if !content.opens_full_width() {
            for direction in [
                Direction::Right,
                Direction::Down,
                Direction::Up,
                Direction::Left,
            ] {
                if self.split_focused(direction, content.clone(), bounds) {
                    return true;
                }
            }
        }
        let id = self.next_id;
        self.next_id += 1;
        self.dock.push_to_focused_leaf(Pane { id, content });
        // push_to_focused_leaf appends without selecting; both guides and
        // narrow-window fallback editors must become visible immediately.
        if let Some(path) = self.dock.find_tab_from(|pane| pane.id == id) {
            let _ = self.dock.set_active_tab(path);
            self.dock.set_focused_node_and_surface(path.node_path());
        }
        true
    }
}

fn snapshot_node(
    tree: &Tree<Pane>,
    index: NodeIndex,
    encode: &impl Fn(&PaneContent) -> Option<StoredView>,
) -> Option<LayoutNode> {
    match &tree[index] {
        Node::Leaf(leaf) => {
            let tabs: Vec<LayoutTab> = leaf
                .tabs
                .iter()
                .filter_map(|pane| {
                    encode(&pane.content).map(|view| LayoutTab { id: pane.id, view })
                })
                .collect();
            if tabs.is_empty() {
                return None;
            }
            let active = leaf
                .tabs
                .get(leaf.active.0)
                .and_then(|pane| tabs.iter().position(|tab| tab.id == pane.id))
                .unwrap_or(0);
            Some(LayoutNode::Leaf { tabs, active })
        }
        Node::Horizontal(split) => snapshot_split(tree, index, split.fraction, false, encode),
        Node::Vertical(split) => snapshot_split(tree, index, split.fraction, true, encode),
        Node::Empty => None,
    }
}

fn snapshot_split(
    tree: &Tree<Pane>,
    index: NodeIndex,
    fraction: f32,
    vertical: bool,
    encode: &impl Fn(&PaneContent) -> Option<StoredView>,
) -> Option<LayoutNode> {
    let first = snapshot_node(tree, index.left(), encode);
    let second = snapshot_node(tree, index.right(), encode);
    match (first, second) {
        (Some(first), Some(second)) => Some(LayoutNode::Split {
            vertical,
            fraction,
            first: Box::new(first),
            second: Box::new(second),
        }),
        (Some(node), None) | (None, Some(node)) => Some(node),
        (None, None) => None,
    }
}

enum ResolvedNode {
    Leaf {
        tabs: Vec<Pane>,
        active: usize,
    },
    Split {
        vertical: bool,
        fraction: f32,
        first: Box<ResolvedNode>,
        second: Box<ResolvedNode>,
    },
}

fn resolve_node(
    node: &LayoutNode,
    decode: &mut impl FnMut(&StoredView) -> Option<PaneContent>,
) -> Option<ResolvedNode> {
    match node {
        LayoutNode::Leaf { tabs, active } => {
            let tabs: Vec<Pane> = tabs
                .iter()
                .filter_map(|tab| {
                    decode(&tab.view).map(|content| Pane {
                        id: tab.id,
                        content,
                    })
                })
                .collect();
            if tabs.is_empty() {
                return None;
            }
            Some(ResolvedNode::Leaf {
                active: (*active).min(tabs.len() - 1),
                tabs,
            })
        }
        LayoutNode::Split {
            vertical,
            fraction,
            first,
            second,
        } => {
            let first = resolve_node(first, decode);
            let second = resolve_node(second, decode);
            match (first, second) {
                (Some(first), Some(second)) => Some(ResolvedNode::Split {
                    vertical: *vertical,
                    fraction: fraction.clamp(0.05, 0.95),
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(node), None) | (None, Some(node)) => Some(node),
                (None, None) => None,
            }
        }
        LayoutNode::Unknown => None,
    }
}

fn leftmost_tabs(node: &ResolvedNode) -> Vec<Pane> {
    match node {
        ResolvedNode::Leaf { tabs, .. } => tabs.clone(),
        ResolvedNode::Split { first, .. } => leftmost_tabs(first),
    }
}

/// The new (right/bottom) subtree is split off first; its leftmost leaf holds
/// the snapshot's first leaf so deeper recursion can split inside it.
fn build(dock: &mut DockState<Pane>, node: ResolvedNode, index: NodeIndex) {
    match node {
        ResolvedNode::Leaf { .. } => {}
        ResolvedNode::Split {
            vertical,
            fraction,
            first,
            second,
        } => {
            let split = if vertical {
                DockSplit::Below
            } else {
                DockSplit::Right
            };
            let [first_index, second_index] =
                dock.main_surface_mut()
                    .split_tabs(index, split, fraction, leftmost_tabs(&second));
            build(dock, *first, first_index);
            build(dock, *second, second_index);
        }
    }
}

fn conversation_count(node: &ResolvedNode) -> usize {
    match node {
        ResolvedNode::Leaf { tabs, .. } => tabs
            .iter()
            .filter(|pane| pane.content.is_conversation())
            .count(),
        ResolvedNode::Split { first, second, .. } => {
            conversation_count(first) + conversation_count(second)
        }
    }
}

fn active_tab_ids(node: &ResolvedNode) -> std::collections::HashSet<u64> {
    let mut out = std::collections::HashSet::new();
    fn walk(node: &ResolvedNode, out: &mut std::collections::HashSet<u64>) {
        match node {
            ResolvedNode::Leaf { tabs, active } => {
                if let Some(tab) = tabs.get(*active) {
                    out.insert(tab.id);
                }
            }
            ResolvedNode::Split { first, second, .. } => {
                walk(first, out);
                walk(second, out);
            }
        }
    }
    walk(node, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn bounds() -> Rect {
        Rect::from_min_size(pos2(0., 0.), vec2(1200., 700.))
    }

    fn seed_focus(panes: &mut PaneTree, rect: Rect) {
        panes.record_focus(rect, pos2(0., 0.), 1.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn default_is_a_single_unclosable_conversation_pane() {
        let mut panes = PaneTree::conversation();
        assert_eq!(panes.tab_count(), 1);
        assert_eq!(panes.content_of(1), Some(PaneContent::Conversation));
        assert!(!panes.can_close(1));
        assert!(!panes.close(1));
        assert_eq!(panes.tab_count(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn splitting_adds_a_closable_pane_and_focuses_it() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        assert!(panes.split_focused(Direction::Right, PaneContent::Terminal, bounds()));
        assert_eq!(panes.tab_count(), 2);
        assert_eq!(panes.focused_id(), Some(2));
        assert_eq!(panes.content_of(2), Some(PaneContent::Terminal));
        assert!(panes.can_close(2));
        assert!(panes.close(2));
        assert_eq!(panes.tab_count(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn splitting_a_too_small_pane_is_refused() {
        let mut panes = PaneTree::conversation();
        panes.record_focus(
            Rect::from_min_size(pos2(0., 0.), vec2(200., 200.)),
            pos2(0., 0.),
            1.,
        );
        assert!(!panes.split_focused(Direction::Down, PaneContent::Diff, bounds()));
        assert_eq!(panes.tab_count(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn snapshot_restore_keeps_splits_tabs_active_and_focus() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        assert!(panes.split_focused(Direction::Right, PaneContent::Terminal, bounds()));
        let terminal = panes.focused_id().unwrap();
        assert!(panes.split_focused(Direction::Down, PaneContent::Files, bounds()));
        let files = panes.focused_id().unwrap();
        assert!(panes.focus(terminal));
        let snapshot = panes
            .snapshot(|content| {
                Some(match content {
                    PaneContent::Conversation => StoredView::Conversation,
                    PaneContent::Terminal => StoredView::Terminal,
                    PaneContent::Files => StoredView::Files,
                    _ => return None,
                })
            })
            .unwrap();
        assert_eq!(snapshot.focused, Some(terminal));
        let restored = PaneTree::restore(&snapshot, |view| {
            Some(match view {
                StoredView::Conversation => PaneContent::Conversation,
                StoredView::Terminal => PaneContent::Terminal,
                StoredView::Files => PaneContent::Files,
                _ => return None,
            })
        })
        .unwrap();
        assert_eq!(restored.tab_count(), 3);
        assert_eq!(restored.layout().len(), 3);
        assert_eq!(restored.focused_id(), Some(terminal));
        assert_eq!(restored.content_of(terminal), Some(PaneContent::Terminal));
        assert_eq!(restored.content_of(files), Some(PaneContent::Files));
        assert!(restored.content_of(1).is_some_and(|c| c.is_conversation()));
        assert_eq!(restored.tab_ids().len(), 3);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn restore_drops_undecodable_tabs_and_refuses_a_missing_conversation() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        assert!(panes.split_focused(
            Direction::Right,
            PaneContent::Markdown(PathBuf::from("README.md")),
            bounds()
        ));
        let snapshot = panes
            .snapshot(|content| {
                Some(match content {
                    PaneContent::Conversation => StoredView::Conversation,
                    PaneContent::Markdown(path) => StoredView::Markdown {
                        path: path.to_string_lossy().into_owned(),
                    },
                    _ => return None,
                })
            })
            .unwrap();
        let restored = PaneTree::restore(&snapshot, |view| match view {
            StoredView::Conversation => Some(PaneContent::Conversation),
            // The file vanished between save and restore.
            StoredView::Markdown { .. } => None,
            _ => None,
        })
        .unwrap();
        assert_eq!(restored.tab_count(), 1, "only the conversation survives");

        let mut broken = snapshot.clone();
        if let Some(LayoutNode::Split { first, .. }) = &mut broken.root {
            **first = LayoutNode::Leaf {
                tabs: vec![crate::layout::LayoutTab {
                    id: 9,
                    view: StoredView::Files,
                }],
                active: 0,
            };
        }
        assert!(
            PaneTree::restore(&broken, |view| match view {
                StoredView::Conversation => Some(PaneContent::Conversation),
                StoredView::Files => Some(PaneContent::Files),
                StoredView::Markdown { .. } => None,
                _ => None,
            })
            .is_none()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn guide_views_join_the_focused_pane_and_reuse_their_tab() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        assert!(panes.show_view(PaneContent::ImageGuide, bounds()));
        assert_eq!(panes.tab_count(), 2);
        assert_eq!(
            panes.dock.focused_leaf(),
            Some(NodePath::new(SurfaceIndex::main(), NodeIndex::root())),
            "the guide joins the conversation leaf instead of splitting it"
        );
        assert_eq!(panes.focused_id(), Some(2), "the guide tab is active");
        assert_eq!(panes.surface_count(), 1);
        assert!(panes.show_view(PaneContent::ImageGuide, bounds()));
        assert_eq!(panes.tab_count(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn type_views_can_be_opened_repeatedly_without_a_count_limit() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        let mut ids = Vec::new();
        for _ in 0..3 {
            assert!(panes.show_view(PaneContent::Files, bounds()));
            ids.push(panes.focused_id().expect("new files pane is focused"));
        }
        assert_eq!(panes.tab_count(), 4);
        assert_eq!(ids.len(), 3);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3, "each open request creates a distinct pane");
        let files = panes
            .layout()
            .into_iter()
            .flat_map(|leaf| leaf.tabs)
            .filter(|tab| tab.content == PaneContent::Files)
            .count();
        assert_eq!(files, 3);
        assert_eq!(
            panes.content_of(1),
            Some(PaneContent::Conversation),
            "the conversation pane stays unique and untouched"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn identity_views_reuse_their_tab() {
        let mut panes = PaneTree::conversation();
        seed_focus(&mut panes, bounds());
        let content = PaneContent::Markdown(PathBuf::from("README.md"));
        assert!(panes.show_view(content.clone(), bounds()));
        assert!(panes.show_view(content.clone(), bounds()));
        assert_eq!(panes.tab_count(), 2);
        assert_eq!(
            panes.focused_id().and_then(|id| panes.content_of(id)),
            Some(content)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn show_view_joins_the_focused_pane_when_no_split_fits() {
        let mut panes = PaneTree::conversation();
        seed_focus(
            &mut panes,
            Rect::from_min_size(pos2(0., 0.), vec2(200., 200.)),
        );
        let content = PaneContent::Markdown(PathBuf::from("README.md"));
        assert!(panes.show_view(content.clone(), bounds()));
        assert_eq!(panes.tab_count(), 2);
        assert_eq!(
            panes.focused_id().and_then(|id| panes.content_of(id)),
            Some(content)
        );
    }
}
