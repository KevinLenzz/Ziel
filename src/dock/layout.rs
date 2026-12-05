//! Versioned, UI-free snapshot of one session's dock layout.
//!
//! This is conversation state, not configuration: it is stored in
//! `metadata.json` (native) or the tab's `sessionStorage` (Web), never in the
//! hierarchical TOML. Views that address a document by identity keep a
//! workspace-relative path; everything else is a stable enum tag so an old
//! layout cannot be interpreted as a different view.

use serde::{Deserialize, Serialize};

pub(crate) const VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DockLayout {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub root: Option<LayoutNode>,
    /// Tab that had focus when the layout was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum LayoutNode {
    Leaf {
        tabs: Vec<LayoutTab>,
        #[serde(default)]
        active: usize,
    },
    Split {
        /// `true` for top/bottom, `false` for left/right.
        #[serde(default)]
        vertical: bool,
        /// Fraction occupied by the first (top/left) child.
        #[serde(default = "half")]
        fraction: f32,
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
    /// A node kind written by a newer build. Parsed instead of failing the
    /// whole `metadata.json`; [`DockLayout::retain`] never restores it.
    #[serde(other)]
    Unknown,
}

fn half() -> f32 {
    0.5
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct LayoutTab {
    pub id: u64,
    pub view: StoredView,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "view", rename_all = "snake_case")]
pub(crate) enum StoredView {
    Conversation,
    Diff,
    Usage,
    Terminal,
    Files,
    /// Restore the tab and its placement, never its addresses or page state.
    Browser,
    Markdown {
        /// Workspace-relative path with `/` separators.
        path: String,
    },
    Editor {
        path: String,
    },
    Adapter {
        kind: AdapterKind,
        id: u64,
    },
    Prompt {
        id: String,
    },
    Guide {
        guide: GuideKind,
    },
    /// A view tag written by a newer build; dropped on restore rather than
    /// failing deserialization for the whole session store.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AdapterKind {
    Web,
    Voice,
    Image,
    Document,
    /// An adapter category this build does not know; never restored.
    Unknown,
}

/// Unknown categories deserialize to `Unknown` instead of erroring, so adding a
/// new adapter type later cannot make older builds reject the whole layout.
impl<'de> Deserialize<'de> for AdapterKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "web" => Self::Web,
            "voice" => Self::Voice,
            "image" => Self::Image,
            "document" => Self::Document,
            _ => Self::Unknown,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GuideKind {
    Web,
    Voice,
    Image,
    Document,
    /// A guide category this build does not know; never restored.
    Unknown,
}

impl<'de> Deserialize<'de> for GuideKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "web" => Self::Web,
            "voice" => Self::Voice,
            "image" => Self::Image,
            "document" => Self::Document,
            _ => Self::Unknown,
        })
    }
}

impl DockLayout {
    /// Drops tabs the caller cannot reconstruct and collapses empty leaves.
    /// Returns `false` when nothing usable remains (including a broken or
    /// missing tree), so the caller falls back to a fresh conversation dock.
    pub fn retain(&mut self, keep: impl Fn(&StoredView) -> bool) -> bool {
        if self.version != VERSION {
            return false;
        }
        let Some(mut root) = self.root.take() else {
            return false;
        };
        if !root.retain(&keep) {
            return false;
        }
        // The conversation is the dock anchor: exactly one copy must survive.
        let mut conversation = 0;
        let mut ids = std::collections::HashSet::new();
        root.walk_tabs(&mut |tab| {
            if !ids.insert(tab.id) {
                return;
            }
            if tab.view == StoredView::Conversation {
                conversation += 1;
            }
        });
        if conversation != 1 {
            return false;
        }
        root.drop_duplicate_ids(&mut std::collections::HashSet::new());
        if let Some(focused) = self.focused
            && !root.contains(focused)
        {
            self.focused = None;
        }
        self.root = Some(root);
        true
    }

    #[cfg(test)]
    pub fn tabs(&self) -> impl Iterator<Item = LayoutTab> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.walk_tabs(&mut |tab| out.push(tab.clone()));
        }
        out.into_iter()
    }
}

impl LayoutNode {
    fn retain(&mut self, keep: &impl Fn(&StoredView) -> bool) -> bool {
        match self {
            Self::Leaf { tabs, active } => {
                tabs.retain(|tab| keep(&tab.view));
                if tabs.is_empty() {
                    return false;
                }
                *active = (*active).min(tabs.len() - 1);
                true
            }
            Self::Split {
                fraction,
                first,
                second,
                ..
            } => {
                let first_ok = first.retain(keep);
                let second_ok = second.retain(keep);
                match (first_ok, second_ok) {
                    (true, true) => {
                        if !fraction.is_finite() {
                            *fraction = 0.5;
                        }
                        *fraction = fraction.clamp(0.05, 0.95);
                        true
                    }
                    (true, false) => {
                        *self = std::mem::replace(
                            first.as_mut(),
                            Self::Leaf {
                                tabs: Vec::new(),
                                active: 0,
                            },
                        );
                        true
                    }
                    (false, true) => {
                        *self = std::mem::replace(
                            second.as_mut(),
                            Self::Leaf {
                                tabs: Vec::new(),
                                active: 0,
                            },
                        );
                        true
                    }
                    (false, false) => false,
                }
            }
            Self::Unknown => false,
        }
    }

    fn walk_tabs(&self, visit: &mut impl FnMut(&LayoutTab)) {
        match self {
            Self::Leaf { tabs, .. } => tabs.iter().for_each(visit),
            Self::Split { first, second, .. } => {
                first.walk_tabs(visit);
                second.walk_tabs(visit);
            }
            Self::Unknown => {}
        }
    }

    /// A corrupt snapshot can repeat a tab id; keep the first one only.
    fn drop_duplicate_ids(&mut self, seen: &mut std::collections::HashSet<u64>) {
        match self {
            Self::Leaf { tabs, active } => {
                let mut kept = Vec::with_capacity(tabs.len());
                let active_id = tabs.get(*active).map(|tab| tab.id);
                for tab in tabs.drain(..) {
                    if seen.insert(tab.id) {
                        kept.push(tab);
                    }
                }
                if let Some(id) = active_id {
                    *active = kept.iter().position(|tab| tab.id == id).unwrap_or(0);
                } else {
                    *active = 0;
                }
                *tabs = kept;
            }
            Self::Split { first, second, .. } => {
                first.drop_duplicate_ids(seen);
                second.drop_duplicate_ids(seen);
            }
            Self::Unknown => {}
        }
    }

    fn contains(&self, id: u64) -> bool {
        match self {
            Self::Leaf { tabs, .. } => tabs.iter().any(|tab| tab.id == id),
            Self::Split { first, second, .. } => first.contains(id) || second.contains(id),
            Self::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, view: StoredView) -> LayoutTab {
        LayoutTab { id, view }
    }

    fn leaf(tabs: Vec<LayoutTab>) -> LayoutNode {
        LayoutNode::Leaf { tabs, active: 0 }
    }

    #[test]
    fn missing_or_multiple_conversations_are_rejected() {
        let mut layout = DockLayout {
            version: VERSION,
            root: Some(leaf(vec![tab(1, StoredView::Files)])),
            focused: None,
        };
        assert!(!layout.retain(|_| true));
        let mut layout = DockLayout {
            version: VERSION,
            root: Some(LayoutNode::Split {
                vertical: false,
                fraction: 0.4,
                first: Box::new(leaf(vec![tab(1, StoredView::Conversation)])),
                second: Box::new(leaf(vec![tab(2, StoredView::Conversation)])),
            }),
            focused: None,
        };
        assert!(!layout.retain(|_| true));
    }

    #[test]
    fn invalid_tabs_and_empty_leaves_are_dropped_without_losing_the_anchor() {
        let mut layout = DockLayout {
            version: VERSION,
            root: Some(LayoutNode::Split {
                vertical: true,
                fraction: 0.35,
                first: Box::new(leaf(vec![tab(1, StoredView::Conversation)])),
                second: Box::new(LayoutNode::Split {
                    vertical: false,
                    fraction: 0.6,
                    first: Box::new(leaf(vec![tab(
                        2,
                        StoredView::Markdown {
                            path: "missing.md".into(),
                        },
                    )])),
                    second: Box::new(leaf(vec![tab(3, StoredView::Files)])),
                }),
            }),
            focused: Some(2),
        };
        assert!(layout.retain(|view| *view
            != StoredView::Markdown {
                path: "missing.md".into()
            }));
        assert_eq!(layout.focused, None, "focus on a dropped tab is cleared");
        let views = layout
            .tabs()
            .map(|tab| tab.view.clone())
            .collect::<Vec<_>>();
        assert_eq!(views, vec![StoredView::Conversation, StoredView::Files]);
        match layout.root.unwrap() {
            LayoutNode::Split { vertical: true, .. } => {}
            other => panic!("expected the surviving vertical split, got {other:?}"),
        }
    }

    #[test]
    fn duplicate_ids_are_deduplicated_and_active_stays_valid() {
        let mut layout = DockLayout {
            version: VERSION,
            root: Some(leaf(vec![
                tab(1, StoredView::Conversation),
                tab(1, StoredView::Files),
            ])),
            focused: None,
        };
        assert!(layout.retain(|_| true));
        assert_eq!(layout.tabs().count(), 1);
        assert_eq!(layout.focused, None);
    }

    #[test]
    fn unknown_view_from_a_newer_build_parses_and_is_dropped() {
        // A future build may write a view tag this build does not know. It must
        // parse (so the rest of metadata.json stays readable) and then be
        // removed along with its tab.
        let json = r#"{
            "version": 1,
            "root": {
                "kind": "leaf",
                "tabs": [
                    {"id": 1, "view": {"view": "conversation"}},
                    {"id": 2, "view": {"view": "hologram"}}
                ],
                "active": 1
            },
            "focused": 2
        }"#;
        let mut layout: DockLayout = serde_json::from_str(json).expect("unknown tag must parse");
        assert!(layout.retain(|view| !matches!(view, StoredView::Unknown)));
        let views = layout
            .tabs()
            .map(|tab| tab.view.clone())
            .collect::<Vec<_>>();
        assert_eq!(views, vec![StoredView::Conversation]);
        assert_eq!(layout.focused, None, "focus on the dropped tab is cleared");
    }

    #[test]
    fn unknown_node_kind_parses_without_a_usable_layout() {
        let json = r#"{
            "version": 1,
            "root": {"kind": "grid", "cells": []}
        }"#;
        let mut layout: DockLayout = serde_json::from_str(json).expect("unknown node must parse");
        assert!(!layout.retain(|_| true));
    }

    #[test]
    fn unknown_adapter_category_parses_and_is_not_restorable() {
        let json = r#"{"view": "adapter", "kind": "video", "id": 7}"#;
        let view: StoredView = serde_json::from_str(json).expect("unknown adapter kind must parse");
        assert_eq!(
            view,
            StoredView::Adapter {
                kind: AdapterKind::Unknown,
                id: 7,
            }
        );
    }
}
