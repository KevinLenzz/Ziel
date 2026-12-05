//! Application composition: state, window, sidebar, composer and pane UI.
//!
//! `Harness` and its data types stay in the crate root so child modules can
//! borrow its private fields; these modules only implement behavior.

mod composer;
mod conversation;
mod panes;
mod sidebar;
mod state;
mod view;
