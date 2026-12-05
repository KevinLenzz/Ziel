//! AccessKit descriptors for hand-painted controls.
//!
//! egui creates AccessKit nodes for its standard widgets, and any [`Response`]
//! can carry a node through [`egui::Response::widget_info`]. However, the app
//! paints most of its own rows and icon buttons with `ui.interact`, so without
//! an explicit description those controls are missing from the AT-SPI / UI
//! Automation tree. External agents (for example `agent-desktop`) then see a
//! window with only the default egui widgets and cannot operate the custom
//! sidebar, file tree, or composer toggles.
//!
//! These helpers attach the missing role, name, selected/expanded state and
//! the semantic actions that accessibility clients expect. They are shared by
//! native and wasm; on wasm egui's AccessKit output is discarded, but the same
//! descriptors keep the control rendering code branch-free.
//!
//! Expand/Collapse requests are not converted to clicks by egui core, so
//! [`disclosure`] advertises them and [`disclosure_toggle`] turns an incoming
//! request into a state change.

use eframe::egui::{self, Response};

/// Describes a custom icon button that behaves as a checkbox/switch.
///
/// egui maps `WidgetInfo::selected` to the AccessKit `Toggled` property, and
/// `Sense::click` already contributes the Click action, so assistive clients
/// can both read the state and activate the control.
pub(crate) fn toggle(response: &Response, label: &str, toggled: bool) {
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, response.enabled(), toggled, label)
    });
}

/// Describes a custom row that selects one item in a list or tree.
///
/// `level` is zero-based, matching AccessKit. `position` and `set_size` are
/// zero-based set indices, so callers pass the item index and the number of
/// siblings. Selection is written directly because `WidgetInfo::selected`
/// maps to `Toggled`, which is wrong for tree items.
pub(crate) fn tree_item(
    response: &Response,
    label: &str,
    selected: bool,
    level: usize,
    position: Option<usize>,
    set_size: Option<usize>,
) {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, response.enabled(), label));
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_level(level);
        node.set_selected(selected);
        if let Some(position) = position {
            node.set_position_in_set(position);
        }
        if let Some(set_size) = set_size {
            node.set_size_of_set(set_size);
        }
    });
}

/// Describes a disclosure row (collapsible group header) and advertises the
/// Expand/Collapse actions. Call with the state *before* handling a click so
/// the current frame reports the state the user is looking at.
pub(crate) fn disclosure(ui: &egui::Ui, response: &Response, label: &str, expanded: bool) {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, response.enabled(), label)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_expanded(expanded);
        node.add_action(egui::accesskit::Action::Expand);
        node.add_action(egui::accesskit::Action::Collapse);
    });
}

/// Returns true when an assistive client asked to flip `expanded` with an
/// Expand or Collapse request. egui only auto-clicks widgets, so the caller
/// owns the state transition.
pub(crate) fn disclosure_toggle(ui: &egui::Ui, response: &Response, expanded: bool) -> bool {
    ui.input(|input| {
        let expand =
            input.has_accesskit_action_request(response.id, egui::accesskit::Action::Expand);
        let collapse =
            input.has_accesskit_action_request(response.id, egui::accesskit::Action::Collapse);
        (expand && !expanded) || (collapse && expanded)
    })
}

/// Sets the zero-based hierarchy level on an already-described node.
pub(crate) fn level(response: &Response, level: usize) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_level(level));
}

/// Adds supplementary text that screen readers announce after the label.
pub(crate) fn describe(response: &Response, description: &str) {
    if description.is_empty() {
        return;
    }
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_description(description));
}

/// Exposes text that was painted directly (not through an egui label).
///
/// The returned node has the Label role; AccessKit's AT-SPI bridge uses the
/// value of a Label node as its accessible name, so `agent-desktop snapshot`
/// and screen readers can read it.
pub(crate) fn painted_label(ui: &mut egui::Ui, id: egui::Id, rect: egui::Rect, text: &str) {
    if text.trim().is_empty() || !rect.is_positive() {
        return;
    }
    let response = ui.interact(rect, id, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// Describes an icon that opens a URL.
pub(crate) fn link(response: &Response, label: &str, url: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, response.enabled(), label));
    describe(response, url);
}

/// Describes an animated in-flight indicator. Leaving the numeric value unset
/// tells clients the progress is indeterminate.
pub(crate) fn progress(response: &Response, label: &str) {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, response.enabled(), label)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Id, Rect, Sense, pos2, vec2};

    fn update(ctx: &Context) -> egui::accesskit::TreeUpdate {
        ctx.enable_accesskit();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(480., 320.))),
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_response(vec2(80., 20.), Sense::click());
                toggle(&response, "Mute", true);
                let row = ui.allocate_response(vec2(80., 20.), Sense::click());
                tree_item(&row, "Row", true, 2, Some(1), Some(4));
                painted_label(ui, Id::unique("painted"), row.rect, "Painted");
            },
        );
        output.textures_delta.clear();
        output
            .platform_output
            .accesskit_update
            .expect("accesskit is enabled")
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn custom_controls_carry_role_name_and_state() {
        let ctx = Context::default();
        let update = update(&ctx);
        let find = |label: &str| {
            update
                .nodes
                .iter()
                .map(|(_, node)| node)
                .find(|node| node.label() == Some(label) || node.value() == Some(label))
                .unwrap_or_else(|| panic!("missing accessibility node {label:?}"))
        };
        let mute = find("Mute");
        assert_eq!(mute.role(), egui::Role::CheckBox);
        assert_eq!(
            mute.toggled(),
            Some(egui::accesskit::Toggled::True),
            "toggle state must be readable"
        );
        let row = find("Row");
        assert_eq!(row.role(), egui::Role::TreeItem);
        assert_eq!(row.level(), Some(2));
        assert_eq!(row.position_in_set(), Some(1));
        assert_eq!(row.size_of_set(), Some(4));
        assert_eq!(row.is_selected(), Some(true));
        find("Painted");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn expand_and_collapse_requests_flip_the_state() {
        let ctx = Context::default();
        let mut response_id = None;
        let mut run = |action: Option<egui::accesskit::Action>, expanded: bool| {
            let mut events = Vec::new();
            if let (Some(action), Some(target)) = (action, response_id) {
                events.push(egui::Event::AccessKitActionRequest(
                    egui::accesskit::ActionRequest {
                        action,
                        target_tree: egui::accesskit::TreeId::ROOT,
                        target_node: target,
                        data: None,
                    },
                ));
            }
            let mut requested = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(480., 320.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_response(vec2(80., 20.), Sense::click());
                    response_id = Some(response.id.accesskit_id());
                    disclosure(ui, &response, "Group", expanded);
                    requested = disclosure_toggle(ui, &response, expanded);
                },
            );
            output.textures_delta.clear();
            requested
        };
        let _ = run(None, false);
        assert!(run(Some(egui::accesskit::Action::Expand), false));
        assert!(!run(Some(egui::accesskit::Action::Expand), true));
        assert!(run(Some(egui::accesskit::Action::Collapse), true));
        assert!(!run(Some(egui::accesskit::Action::Collapse), false));
    }
}
