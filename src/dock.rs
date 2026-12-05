//! Dock layout, pane control, and workspace views.

pub(crate) mod browser;
pub(crate) mod file_tree;
pub(crate) mod layout;
pub(crate) mod layout_ui;
pub(crate) mod pane_control;
pub(crate) mod panes;
pub(crate) mod terminal;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
