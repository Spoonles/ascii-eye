//! Windows API: what both programs use, plus the few libraries that are loaded by hand.
//!
//! A library that is not on the system's "known" list would first be looked for next to the exe, so a planted
//! file could get in. Those (dwmapi, wtsapi32, gdiplus, ucrtbase) are loaded from System32 only, by `dynamic!`.

pub use std::ptr::{null, null_mut};
pub use windows_sys::Win32::Foundation::*;
pub use windows_sys::Win32::Graphics::Gdi::*;
pub use windows_sys::Win32::System::LibraryLoader::*;
pub use windows_sys::Win32::System::Threading::*;
pub use windows_sys::Win32::UI::WindowsAndMessaging::*;
pub use windows_sys::core::{GUID, PCWSTR};
pub use windows_sys::w;

/// Text for Windows. A zero inside would cut it short, so zeros are dropped.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().filter(|&c| c != 0).chain([0]).collect()
}

/// Text from a buffer that ends with a zero.
pub fn narrow(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

/// A library from System32 and nowhere else.
pub fn system_library(name: &str) -> HMODULE {
    unsafe { LoadLibraryExW(wide(name).as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

/// Declares functions of a library that is loaded at the first call. If there is no such function, the call returns the value after `=`.
#[macro_export]
macro_rules! dynamic {
    ($dll:literal, $abi:literal, { $(fn $name:ident($($arg:ident: $t:ty),* $(,)?) -> $r:ty = $fail:expr;)* }) => {
        #[allow(non_snake_case)]
        struct Table { $($name: Option<unsafe extern $abi fn($($t),*) -> $r>,)* }
        // pointers to code never change after loading
        unsafe impl Send for Table {}
        unsafe impl Sync for Table {}
        static TABLE: std::sync::OnceLock<Table> = std::sync::OnceLock::new();

        #[cold]
        fn load() -> Table {
            let lib = $crate::win::system_library($dll);
            unsafe {
                Table { $($name: if lib.is_null() { None } else {
                    std::mem::transmute::<$crate::win::FARPROC, Option<unsafe extern $abi fn($($t),*) -> $r>>(
                        $crate::win::GetProcAddress(lib, concat!(stringify!($name), "\0").as_ptr()))
                },)* }
            }
        }

        $(
            #[allow(non_snake_case, clippy::missing_safety_doc, clippy::too_many_arguments)]
            #[inline]
            pub unsafe fn $name($($arg: $t),*) -> $r {
                match TABLE.get_or_init(load).$name { Some(f) => unsafe { f($($arg),*) }, None => $fail }
            }
        )*
    };
}

pub mod dwm {
    use super::*;
    use std::ffi::c_void;
    dynamic!("dwmapi.dll", "system", {
        fn DwmGetWindowAttribute(h: HWND, attribute: u32, value: *mut c_void, size: u32) -> i32 = -1;
        fn DwmSetWindowAttribute(h: HWND, attribute: u32, value: *const c_void, size: u32) -> i32 = -1;
    });
}

pub mod wts {
    use super::*;
    dynamic!("wtsapi32.dll", "system", {
        fn WTSRegisterSessionNotification(h: HWND, flags: u32) -> BOOL = 0;
    });
}

/// Libraries that Windows itself loads later also come from System32 only.
pub fn only_system_dlls() {
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

/// A 32-bit picture in memory with its own device context.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub width: i32,
    pub height: i32,
}

impl Canvas {
    /// None if there is no memory for the picture.
    pub fn new(width: i32, height: i32) -> Option<Canvas> {
        if width <= 0 || height <= 0 {
            return None;
        }
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height; // the first line is the top one
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Canvas { dc, bitmap, old, bits: bits.cast(), width, height })
        }
    }

    /// The points, line by line. Call GdiFlush before mixing this with GDI drawing.
    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.width as usize * self.height as usize) }
    }

    /// Copies a part of the picture.
    pub fn blit(&self, target: HDC, x: i32, y: i32, w: i32, h: i32, from_x: i32, from_y: i32) {
        unsafe { BitBlt(target, x, y, w, h, self.dc, from_x, from_y, SRCCOPY) };
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// A brush that deletes itself.
pub struct Brush(pub HBRUSH);

impl Brush {
    pub fn new(rgb: i32) -> Brush {
        Brush(unsafe { CreateSolidBrush(colorref(rgb)) })
    }

    pub fn fill(&self, dc: HDC, l: i32, t: i32, r: i32, b: i32) {
        if r > l && b > t {
            unsafe { FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, self.0) };
        }
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

/// 0xRRGGBB to the order of GDI.
pub fn colorref(rgb: i32) -> COLORREF {
    let c = rgb as u32;
    (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
}

/// A colour between two others.
pub fn mix(from: i32, to: i32, part: f32) -> i32 {
    let mut c = 0;
    for shift in [16, 8, 0] {
        let (a, b) = (from >> shift & 255, to >> shift & 255);
        c |= ((a as f32 + (b - a) as f32 * part + 0.5) as i32) << shift;
    }
    c
}

pub fn cursor() -> Option<POINT> {
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}

/// The process that owns a window, if it is this very app: another program may use the same title.
pub fn owner_process(h: HWND, exe_name: &str) -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    let path = process_path(pid)?;
    let name = path.rsplit('\\').next()?;
    name.to_lowercase().eq(&exe_name.to_lowercase()).then_some(pid)
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut n = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut n);
        CloseHandle(p);
        (ok != 0).then(|| narrow(&buffer))
    }
}

/// Opens a file, a program or a page of Windows the way a double click does.
pub fn open(file: &str, arguments: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let r = unsafe { ShellExecuteW(null_mut(), null(), wide(file).as_ptr(), wide(arguments).as_ptr(), null(), SW_SHOWNORMAL) };
    r as usize > 32
}

/// C:\Windows\System32.
pub fn system_folder() -> String {
    let mut b = [0u16; 300];
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(b.as_mut_ptr(), b.len() as u32) };
    narrow(&b)
}
