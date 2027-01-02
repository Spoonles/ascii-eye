//! settings.ini: reading with every value checked, and safe writing.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// "key=value" lines; the last one wins.
pub struct Ini(Vec<(String, String)>);

impl Ini {
    pub fn parse(text: &str) -> Ini {
        Ini(text.split('\n').filter_map(|l| l.split_once('=')).filter(|(k, _)| !k.is_empty())
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().rev().find(|p| p.0 == key).map(|p| p.1.as_str())
    }

    pub fn switch(&self, key: &str, target: &mut bool) {
        match self.get(key) {
            Some("0") => *target = false,
            Some("1") => *target = true,
            _ => {}
        }
    }

    /// Only digits, and it has to fit the type.
    pub fn digits<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.get(key).filter(|v| v.bytes().all(|b| b.is_ascii_digit())).and_then(|v| v.parse().ok())
    }

    /// A whole number moved into the range.
    pub fn number(&self, key: &str, min: i32, max: i32, target: &mut i32) {
        if let Some(n) = self.digits::<i32>(key) {
            *target = n.clamp(min, max);
        }
    }

    /// The same for a number that may be negative.
    pub fn signed(&self, key: &str, min: i32, max: i32, target: &mut i32) {
        if let Some(n) = self.get(key).and_then(|v| v.parse::<i32>().ok()) {
            *target = n.clamp(min, max);
        }
    }

    pub fn color(&self, key: &str, target: &mut i32) {
        if let Some(c) = self.get(key).and_then(color) {
            *target = c;
        }
    }

    /// One of the names, or its number.
    pub fn choice(&self, key: &str, names: &[&str]) -> Option<usize> {
        let v = self.get(key)?;
        names.iter().position(|n| *n == v).or_else(|| v.parse::<usize>().ok().filter(|&i| i < names.len()))
    }
}

/// "RRGGBB", 0..FFFFFF.
pub fn color(text: &str) -> Option<i32> {
    let t = text.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    i32::from_str_radix(t, 16).ok().filter(|c| (0..=0xFFFFFF).contains(c))
}

/// Colours separated with commas; wrong ones are skipped.
pub fn colors(text: &str, max: usize) -> Vec<i32> {
    text.split(',').filter_map(color).take(max).collect()
}

pub fn color_text(colors: &[i32]) -> String {
    colors.iter().map(|c| format!("{c:06X}")).collect::<Vec<_>>().join(",")
}

/// The path of this very program.
pub fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// settings.ini next to the program.
pub fn path() -> PathBuf {
    exe().with_file_name("settings.ini")
}

const MAX_BYTES: u64 = 16 * 1024; // a real file is about 1 KB

/// None if there is no file, or it is unreadable or far too large to be ours.
pub fn load(path: &Path) -> Option<String> {
    for _ in 0..10 {
        match read(path) {
            Ok(text) => return text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            // busy for a moment: another program reads or replaces it
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    }
    None
}

fn read(path: &Path) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Ok(None);
    }
    // Notepad may have saved it as "Unicode"
    Ok(Some(match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    }))
}

/// Writes a temporary file and swaps it in, so a crash cannot leave a broken file.
pub fn save(path: &Path, text: &str) -> io::Result<()> {
    let temp = path.with_extension("ini.tmp");
    let mut f = std::fs::File::create(&temp)?;
    f.write_all(text.as_bytes())?;
    drop(f);
    for _ in 0..10 {
        if std::fs::rename(&temp, path).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5)); // the wallpaper is reading the old one
    }
    std::fs::rename(&temp, path)
}
