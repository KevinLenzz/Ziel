//! Application composition: state, window, sidebar, composer and pane UI.
//!
//! `Harness` and its data types stay in the crate root so child modules can
//! borrow its private fields; these modules only implement behavior.

mod art;
mod composer;
mod conversation;
pub(crate) mod files;
pub(crate) mod header;
pub(crate) mod menus;
mod panes;
pub(crate) mod rows;
pub(crate) mod session_ui;
mod sidebar;
mod state;
mod view;
pub(crate) mod window;
