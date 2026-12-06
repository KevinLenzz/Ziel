//! Capabilities shared by the native and browser builds.
//!
//! Platform-specific effects stay behind the small modules in this tree. The
//! browser build never pretends it can run a local process or read a local
//! repository; callers receive an explicit unavailable error and render it in
//! the same place a native error would appear.

pub(crate) mod diff;
pub(crate) mod policy;
