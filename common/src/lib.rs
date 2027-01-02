//! Everything ASCII Eye and ASCII AI share: the wallpaper window, the settings controls, the installer.
#![cfg(windows)]
#![allow(unsafe_op_in_unsafe_fn, clippy::missing_safety_doc, clippy::too_many_arguments)]

pub mod app;
pub mod gdip;
pub mod glyphs;
pub mod ini;
pub mod lang;
pub mod math;
pub mod palette;
pub mod random;
pub mod setup;
pub mod ui;
pub mod win;
