//! Interface texts. Every lang/xx.txt file is built into the exe.
//! English is the default and fills any text a translation is missing.

use crate::win::*;
use std::cell::Cell;
use std::cmp::Ordering;
use std::sync::OnceLock;
use windows_sys::Win32::Globalization::{CSTR_LESS_THAN, CompareStringEx, NORM_IGNORECASE};

pub const DEFAULT: &str = "en";

/// Code and text of a language file.
pub type Files = &'static [(&'static str, &'static str)];

static FILES: OnceLock<Files> = OnceLock::new();
thread_local!(static CURRENT: Cell<&'static str> = const { Cell::new("") });

pub fn init(files: Files) {
    let _ = FILES.set(files);
    use_language(DEFAULT);
}

fn file(code: &str) -> Option<&'static str> {
    FILES.get()?.iter().find(|f| f.0 == code).map(|f| f.1)
}

fn find(text: &'static str, key: &str) -> Option<&'static str> {
    text.trim_start_matches('\u{FEFF}').lines().filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
}

/// The text in the current language.
pub fn t(key: &'static str) -> &'static str {
    find(CURRENT.get(), key).or_else(|| find(file(DEFAULT)?, key)).unwrap_or(key)
}

pub fn right_to_left() -> bool {
    t("dir") == "rtl"
}

/// Switches the language; an unknown code means English.
pub fn use_language(code: &str) {
    CURRENT.set(file(code).or_else(|| file(DEFAULT)).unwrap_or(""));
}

pub fn exists(code: &str) -> bool {
    file(code).is_some()
}

/// Code and own name of every language: English first, the rest by name.
pub fn all() -> Vec<(&'static str, &'static str)> {
    let mut list: Vec<_> = FILES.get().copied().unwrap_or(&[]).iter().map(|f| (f.0, find(f.1, "name").unwrap_or(f.0))).collect();
    list.sort_by(|a, b| match (a.0 == DEFAULT, b.0 == DEFAULT) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => compare(a.1, b.1),
    });
    list
}

fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (wide(a), wide(b));
    // an empty locale name is the invariant one
    match unsafe { CompareStringEx(w!(""), NORM_IGNORECASE, a.as_ptr(), -1, b.as_ptr(), -1, null(), null(), 0) } {
        CSTR_LESS_THAN => Ordering::Less,
        3 => Ordering::Greater,
        _ => Ordering::Equal,
    }
}
