//! ASCII Eye: live wallpaper with an eye made of characters that follows the cursor.
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn, non_snake_case)]

mod art;
mod clipboard;
mod eye;
mod name_dialog;
mod settings;
mod style_code;
mod window;

use common::app::{self, App};
use common::lang;

static APP: App = App {
    name: "AsciiEye",
    title: "ASCII Eye",
    version: concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR")),
    about: "An eye made of characters on your desktop",
    publisher: "ASCII Eye (open source, MIT)",
    url: "https://github.com/Spoonles/ascii-eye",
    old_title: "ASCII Око — налаштування", // of version 1.0
    old_shortcut: "ASCII Око",
    languages: include!(concat!(env!("OUT_DIR"), "/lang.rs")),
    first_language: || lang::DEFAULT,
    settings: window::open,
    wallpaper: app::wallpaper::<eye::Eye>,
};

fn main() {
    std::process::exit(app::main(&APP));
}
