//! Shared egui foundations: theme, icons, widgets, accessibility and input.

pub(crate) mod a11y;
#[cfg(target_arch = "wasm32")]
pub(crate) mod a11y_web;
pub(crate) mod clipboard;
pub(crate) mod i18n;
pub(crate) mod icons;
pub(crate) mod image_output;
pub(crate) mod keymap;
pub(crate) mod marker_rail;
pub(crate) mod queue_ui;
pub(crate) mod sidebar_motion;
pub(crate) mod text_overlay;
pub(crate) mod theme;
pub(crate) mod widgets;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod window_controls;
