//! Text in the clipboard.

use common::win::{HWND, null};
use std::io::{Error, Result};
use std::time::Duration;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};

const UNICODE_TEXT: u32 = 13;
/// A style code is much shorter; the rest of a huge text is not even read.
const MAX_UNITS: usize = 10_000;

struct Open;

impl Open {
    /// Another program may hold the clipboard at this moment.
    fn new(owner: HWND) -> Result<Open> {
        for _ in 0..8 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Open);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if unsafe { OpenClipboard(owner) } != 0 { Ok(Open) } else { Err(Error::last_os_error()) }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

pub fn copy(owner: HWND, text: &str) -> Result<()> {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = Open::new(owner)?;
    unsafe {
        if EmptyClipboard() == 0 {
            return Err(Error::last_os_error());
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        let to = GlobalLock(memory).cast::<u16>();
        if to.is_null() {
            let e = Error::last_os_error();
            GlobalFree(memory);
            return Err(e);
        }
        to.copy_from_nonoverlapping(units.as_ptr(), units.len());
        GlobalUnlock(memory);
        // from now on the memory belongs to Windows
        if SetClipboardData(UNICODE_TEXT, memory).is_null() {
            let e = Error::last_os_error();
            GlobalFree(memory);
            return Err(e);
        }
    }
    Ok(())
}

/// The beginning of the text, empty if there is something else in the clipboard.
pub fn paste(owner: HWND) -> Result<String> {
    let _open = Open::new(owner)?;
    unsafe {
        if IsClipboardFormatAvailable(UNICODE_TEXT) == 0 {
            return Ok(String::new());
        }
        let memory = GetClipboardData(UNICODE_TEXT);
        let from = if memory.is_null() { null() } else { GlobalLock(memory).cast::<u16>() };
        if from.is_null() {
            return Err(Error::last_os_error());
        }
        let units = std::slice::from_raw_parts(from, (GlobalSize(memory) / 2).min(MAX_UNITS));
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..end]);
        GlobalUnlock(memory);
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::win::null_mut;
    use windows_sys::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};

    #[test]
    fn there_and_back() {
        // a window station has its own clipboard, so the test does not touch the real one
        let station = unsafe { CreateWindowStationW(null(), 0, 0x37F, null()) };
        assert!(!station.is_null() && unsafe { SetProcessWindowStation(station) } != 0);
        copy(null_mut(), "").unwrap();
        assert_eq!(paste(null_mut()).unwrap(), "");
        copy(null_mut(), "EYE1 Ї 😀").unwrap();
        assert_eq!(paste(null_mut()).unwrap(), "EYE1 Ї 😀");
        copy(null_mut(), &"я".repeat(MAX_UNITS + 5)).unwrap();
        assert_eq!(paste(null_mut()).unwrap().chars().count(), MAX_UNITS);
    }
}
