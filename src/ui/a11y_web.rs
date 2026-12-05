//! Lightweight browser accessibility exposure for the wasm build.
//!
//! eframe's web backend leaves AccessKit unimplemented, so the egui canvas is
//! opaque to the browser's accessibility tree and to browser automation. This
//! module mirrors the dock structure (panes → tabs) into a visually hidden ARIA
//! tree (`role="tree"` → `treeitem` → `group` → `treeitem`) that screen readers
//! can navigate.
//!
//! It is deliberately structure-only: message bodies and file contents are not
//! duplicated. The DOM is rebuilt only when the structure signature changes
//! (pane/tab ids, active tabs, focus, or visibility), so an idle frame costs a
//! single string allocation.

use std::cell::RefCell;
use std::fmt::Write as _;

use crate::i18n::{Key, t};
use crate::{Harness, panes::PaneLeafSummary};

const CONTAINER_ID: &str = "ziel-a11y-tree";
/// Standard visually-hidden styling: present in the accessibility tree, not
/// painted over the canvas.
const CONTAINER_STYLE: &str = "position:absolute;width:1px;height:1px;margin:-1px;padding:0;\
overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap;border:0;";

thread_local! {
    static EXPOSED: RefCell<Option<Exposed>> = const { RefCell::new(None) };
}

struct Exposed {
    container: web_sys::Element,
    signature: String,
}

/// Mirrors the current dock into the hidden ARIA tree. `visible` is false while
/// the settings screen covers the workspace.
pub(crate) fn sync(harness: &Harness, visible: bool) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let leaves = harness.panes.layout();
    EXPOSED.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let Some(container) = create_container(&document, &body) else {
                return;
            };
            *slot = Some(Exposed {
                container,
                signature: String::new(),
            });
        }
        let exposed = slot.as_mut().expect("inserted above");
        let next = signature(visible, &leaves);
        if exposed.signature == next {
            return;
        }
        rebuild(&exposed.container, harness, &leaves, visible);
        exposed.signature = next;
    });
}

fn signature(visible: bool, leaves: &[PaneLeafSummary]) -> String {
    let mut out = String::new();
    let _ = write!(out, "{visible}");
    for (index, leaf) in leaves.iter().enumerate() {
        let _ = write!(out, "|{index}:{}:", leaf.focused);
        for tab in &leaf.tabs {
            let _ = write!(out, "{}:{:?}:{},", tab.id, tab.content, tab.active);
        }
    }
    out
}

fn create_container(
    document: &web_sys::Document,
    body: &web_sys::HtmlElement,
) -> Option<web_sys::Element> {
    // A hot reload can leave the previous node behind.
    if let Some(existing) = document.get_element_by_id(CONTAINER_ID) {
        existing.remove();
    }
    let container = document.create_element("div").ok()?;
    set(&container, "id", CONTAINER_ID);
    set(&container, "role", "tree");
    set(&container, "style", CONTAINER_STYLE);
    let _ = body.append_child(&container);
    Some(container)
}

fn rebuild(
    container: &web_sys::Element,
    harness: &Harness,
    leaves: &[PaneLeafSummary],
    visible: bool,
) {
    while let Some(child) = container.first_child() {
        let _ = container.remove_child(&child);
    }
    if !visible {
        set(container, "hidden", "");
        return;
    }
    let _ = container.remove_attribute("hidden");
    let lang = harness.book.language;
    set(container, "aria-label", t(lang, Key::A11yPaneTree));
    let Some(document) = container.owner_document() else {
        return;
    };
    let pane_word = t(lang, Key::A11yPane);
    for (index, leaf) in leaves.iter().enumerate() {
        let Ok(pane_item) = document.create_element("div") else {
            continue;
        };
        set(&pane_item, "role", "treeitem");
        set(&pane_item, "aria-level", "1");
        set(&pane_item, "aria-expanded", "true");
        set(
            &pane_item,
            "aria-selected",
            if leaf.focused { "true" } else { "false" },
        );
        set(
            &pane_item,
            "aria-label",
            &format!("{pane_word} {}", index + 1),
        );
        let Ok(group) = document.create_element("div") else {
            continue;
        };
        set(&group, "role", "group");
        for (tab_index, tab) in leaf.tabs.iter().enumerate() {
            let Ok(tab_item) = document.create_element("div") else {
                continue;
            };
            set(&tab_item, "role", "treeitem");
            set(&tab_item, "aria-level", "2");
            set(&tab_item, "aria-posinset", &(tab_index + 1).to_string());
            set(&tab_item, "aria-setsize", &leaf.tabs.len().to_string());
            set(
                &tab_item,
                "aria-selected",
                if tab.active { "true" } else { "false" },
            );
            set(
                &tab_item,
                "aria-label",
                &crate::pane_content_title(harness, &tab.content),
            );
            let _ = group.append_child(&tab_item);
        }
        let _ = pane_item.append_child(&group);
        let _ = container.append_child(&pane_item);
    }
}

fn set(element: &web_sys::Element, name: &str, value: &str) {
    let _ = element.set_attribute(name, value);
}

#[cfg(test)]
pub(crate) fn clear_for_test() {
    EXPOSED.with(|slot| {
        if let Some(exposed) = slot.borrow_mut().take() {
            exposed.container.remove();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_test::wasm_bindgen_test;

    fn labels(document: &web_sys::Document) -> Vec<String> {
        let container = document
            .get_element_by_id(CONTAINER_ID)
            .expect("ARIA tree container");
        assert_eq!(container.get_attribute("role").as_deref(), Some("tree"));
        let items = container
            .query_selector_all("[role=treeitem]")
            .expect("query treeitems");
        (0..items.length())
            .filter_map(|index| items.item(index))
            .filter_map(|node| node.dyn_into::<web_sys::Element>().ok())
            .filter_map(|element| element.get_attribute("aria-label"))
            .collect()
    }

    #[wasm_bindgen_test]
    fn mirrors_the_dock_into_a_hidden_aria_tree() {
        let ctx = egui::Context::default();
        let harness = Harness::new(&ctx);
        sync(&harness, true);
        let document = web_sys::window()
            .and_then(|window| window.document())
            .expect("document");
        let names = labels(&document);
        // The default dock has one conversation tab; the tree must expose both
        // the pane container and that tab.
        assert_eq!(names.len(), 2, "unexpected tree items: {names:?}");
        assert!(names.iter().any(|name| !name.is_empty()));
        clear_for_test();
        assert!(
            document.get_element_by_id(CONTAINER_ID).is_none(),
            "test cleanup should remove the DOM node"
        );
    }

    #[wasm_bindgen_test]
    fn hiding_the_workspace_removes_the_tree_from_accessibility() {
        let ctx = egui::Context::default();
        let harness = Harness::new(&ctx);
        sync(&harness, false);
        let document = web_sys::window()
            .and_then(|window| window.document())
            .expect("document");
        let container = document
            .get_element_by_id(CONTAINER_ID)
            .expect("ARIA tree container");
        assert_eq!(container.get_attribute("hidden").as_deref(), Some(""));
        clear_for_test();
    }
}
