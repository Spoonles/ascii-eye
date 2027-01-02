//! Installs the program for the current user and removes it. No administrator rights are needed.

use crate::app::App;
use crate::ini::{self, Ini};
use crate::lang::{self, t};
use crate::ui::{self, Control, Ev, Handler, s};
use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{self, Error, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use windows_sys::Win32::Security::Authorization::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::*;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn uninstall_key(app: &App) -> String {
    format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", app.name) // the list of apps in Windows settings
}

// ---------- folders ----------

fn known_folder(id: &GUID) -> String {
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(id, 0, null_mut(), &mut p) >= 0 && !p.is_null();
        let text = if ok { narrow(std::slice::from_raw_parts(p, windows_len(p))) } else { String::new() };
        CoTaskMemFree(p.cast());
        text
    }
}

unsafe fn windows_len(p: *const u16) -> usize {
    (0..).take_while(|&i| *p.add(i) != 0).count()
}

fn default_dir(app: &App) -> String {
    format!("{}\\Programs\\{}", known_folder(&FOLDERID_LocalAppData), app.name)
}

/// The folder with the installed program, or the usual one if it is not installed yet.
fn install_dir(app: &App) -> String {
    // only a folder on a local drive that really holds the program
    registry_text(&uninstall_key(app), "InstallLocation")
        .filter(|d| d.len() > 3 && d.as_bytes()[1..3] == *b":\\" && Path::new(&exe_in(app, d)).is_file())
        .unwrap_or_else(|| default_dir(app))
}

fn exe_in(app: &App, dir: &str) -> String {
    format!("{dir}\\{}", app.exe_name())
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn this_exe() -> String {
    ini::exe().to_string_lossy().into_owned()
}

/// This very file is the installed one.
pub fn installed(app: &App) -> bool {
    same(&this_exe(), &exe_in(app, &install_dir(app)))
}

fn shortcut_path(name: &str) -> String {
    format!("{}\\{name}.lnk", known_folder(&FOLDERID_Programs))
}

fn drive(dir: &str) -> Vec<u16> {
    wide(&dir[..3])
}

/// The program always gets a folder of its own, so that removing it cannot touch other files. None if the place does not fit.
fn own_folder(app: &App, chosen: &str) -> Option<String> {
    if chosen.trim().is_empty() {
        return None;
    }
    let full = std::path::absolute(chosen).ok()?;
    let dir = full.to_str()?.trim_end_matches('\\');
    let (letter, rest) = (dir.as_bytes().first()?, dir.get(1..)?);
    if !letter.is_ascii_alphabetic() || !rest.starts_with(':') || rest.len() > 1 && !rest.starts_with(":\\") || rest.len() > 180 {
        return None;
    }
    if rest[1..].contains(|c: char| c < ' ' || "<>\"|?*:/".contains(c)) {
        return None;
    }
    let name = rest.rsplit('\\').next()?;
    let dir = if rest.len() > 1 && same(name, app.name) { dir.to_string() } else { format!("{dir}\\{}", app.name) };
    // a network or USB drive may be missing at startup
    (unsafe { GetDriveTypeW(drive(&dir).as_ptr()) } == 3).then_some(dir)
}

fn delete(file: &str) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// ---------- registry ----------

/// A key of the current user that closes itself.
struct Key(HKEY);

impl Key {
    fn create(path: &str) -> io::Result<Key> {
        let mut k = null_mut();
        check(unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()) })?;
        Ok(Key(k))
    }

    fn text(&self, name: &str, value: &str) -> io::Result<()> {
        let v = wide(value);
        check(unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) })
    }

    fn number(&self, name: &str, value: u32) -> io::Result<()> {
        check(unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_DWORD, (&raw const value).cast(), 4) })
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn check(code: u32) -> io::Result<()> {
    if code == 0 { Ok(()) } else { Err(Error::from_raw_os_error(code as i32)) }
}

fn registry_text(path: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 512];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| narrow(&b))
}

// ---------- installation ----------

/// Puts the new program into the folder under a temporary name. Nothing that already works is touched before this succeeds.
fn unpack(app: &App, dir: &str) -> bool {
    let new = exe_in(app, dir) + ".new";
    let mut created = false;
    let usual = same(dir, &default_dir(app));
    let mut work = || -> io::Result<()> {
        if !Path::new(dir).is_dir() {
            std::fs::create_dir_all(dir)?;
            created = true;
        } else if !usual && !Path::new(&exe_in(app, dir)).is_file() && std::fs::read_dir(dir)?.next().is_some() {
            return Err(io::ErrorKind::DirectoryNotEmpty.into()); // somebody else's files
        }
        if !usual {
            protect(dir)?;
        }
        delete(&new)?; // overwriting would keep the permissions of a planted file
        // written anew instead of copied: the mark "downloaded from the internet" would make Windows ask at every start
        let bytes = std::fs::read(ini::exe())?;
        std::fs::File::create_new(&new)?.write_all(&bytes)
    };
    if work().is_ok() {
        return true;
    }
    let _ = delete(&new);
    if created {
        let _ = std::fs::remove_dir(dir);
    }
    false
}

/// Outside the user's own folders Windows lets every user of the computer change files, and this program starts by itself.
/// So only this user, the administrators and the system get access.
fn protect(dir: &str) -> io::Result<()> {
    unsafe {
        let mut system = [0u16; 32];
        if GetVolumeInformationW(drive(dir).as_ptr(), null_mut(), 0, null_mut(), null_mut(), null_mut(), system.as_mut_ptr(), 32) != 0
            && matches!(narrow(&system).as_str(), "FAT32" | "exFAT")
        {
            return Ok(()); // no permissions there
        }
        let user = user_sid()?;
        let rules = wide(&format!("O:{user}D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"));
        let mut all = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), SDDL_REVISION_1, &mut all, null_mut()) == 0 {
            return Err(Error::last_os_error());
        }
        let (mut list, mut owner, mut there, mut usual) = (null_mut(), null_mut(), 0, 0);
        GetSecurityDescriptorDacl(all, &mut there, &mut list, &mut usual);
        GetSecurityDescriptorOwner(all, &mut owner, &mut usual);
        let name = wide(dir);
        // fails in a folder that belongs to somebody else
        let mut r = SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, null_mut(), null_mut(), list, null());
        if r == 0 {
            // possible only now, with full control
            r = SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, owner, null_mut(), null(), null());
        }
        LocalFree(all);
        check(r)
    }
}

/// The user's own identifier, S-1-5-...
fn user_sid() -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(Error::last_os_error());
        }
        let mut b = [0u64; 32];
        let mut n = 0;
        let ok = GetTokenInformation(token, TokenUser, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n);
        CloseHandle(token);
        let mut text = null_mut();
        if ok == 0 || ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text) == 0 {
            return Err(Error::last_os_error());
        }
        let sid = narrow(std::slice::from_raw_parts(text, windows_len(text)));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// "--install" without a window. No folder means the usual one, or the one the program is already in.
pub fn install_quietly(app: &App, folder: Option<String>) -> i32 {
    prepare(app);
    let folder = folder.unwrap_or_else(|| install_dir(app));
    !attempt(app, null_mut(), install(app, null_mut(), &folder)) as i32
}

fn install(app: &App, window: HWND, folder: &str) -> io::Result<bool> {
    let mut old = install_dir(app);
    delete(&(exe_in(app, &old) + ".new"))?; // left by an update that was cut short
    let Some(dir) = own_folder(app, folder).filter(|d| unpack(app, d)) else {
        ui::warning(window, app.title, t("folder.bad"));
        return Ok(false);
    };
    let exe = exe_in(app, &dir);
    let new = format!("{exe}.new");
    if Path::new(&(exe_in(app, &old) + ".new")).is_file() {
        old = dir.clone(); // two names of one folder
    }

    close_running(app);
    if same(&this_exe(), &exe) {
        delete(&new)?;
    } else {
        delete(&exe)?;
        std::fs::rename(&new, &exe)?;
    }
    delete(&format!("{exe}.config"))?; // needed only by versions before 2.0
    let settings = Path::new(&old).join("settings.ini");
    if !same(&old, &dir) && settings.is_file() {
        std::fs::copy(settings, Path::new(&dir).join("settings.ini"))?;
    }

    // An ordinary startup entry. Task Manager stores its on/off switch separately,
    // so reinstalling does not override the user's choice.
    Key::create(RUN_KEY)?.text(app.name, &format!("\"{exe}\" --background"))?;
    let k = Key::create(&uninstall_key(app))?;
    k.text("DisplayName", app.title)?;
    k.text("DisplayVersion", app.version)?;
    k.text("DisplayIcon", &exe)?;
    k.text("Publisher", app.publisher)?;
    if !app.url.is_empty() {
        k.text("URLInfoAbout", app.url)?;
    }
    k.text("InstallLocation", &dir)?;
    k.text("UninstallString", &format!("\"{exe}\" --remove"))?;
    k.number("EstimatedSize", (std::fs::metadata(&exe)?.len() / 1024) as u32)?;
    k.number("NoModify", 1)?;
    k.number("NoRepair", 1)?;
    drop(k);

    if !app.old_shortcut.is_empty() {
        delete(&shortcut_path(app.old_shortcut))?;
    }
    shortcut(app, &exe)?;
    if !same(&old, &dir) && Path::new(&exe_in(app, &old)).is_file() {
        delete_files(app, &old)?; // the program has moved
    }
    open(&exe, "");
    Ok(true)
}

/// Everything except the files, which uninstall.ps1 or `delete_files` removes.
pub fn uninstall(app: &App) -> i32 {
    close_running(app);
    forget(app).is_err() as i32
}

fn forget(app: &App) -> io::Result<()> {
    unsafe {
        let k = Key::create(RUN_KEY)?;
        for r in [RegDeleteValueW(k.0, wide(app.name).as_ptr()), RegDeleteTreeW(HKEY_CURRENT_USER, wide(&uninstall_key(app)).as_ptr())] {
            if r != ERROR_FILE_NOT_FOUND {
                check(r)?;
            }
        }
    }
    delete(&shortcut_path(app.title))
}

/// A running program cannot delete its own file, so the last step is left to cmd, which waits for the exit.
/// The folder goes through a variable that is read last (/v:on): its name never becomes a part of the command.
fn delete_files(app: &App, dir: &str) -> io::Result<()> {
    let exe = app.exe_name();
    for name in ["settings.ini", "settings.ini.tmp", &format!("{exe}.config"), &format!("{exe}.new")] {
        delete(&format!("{dir}\\{name}"))?;
    }
    let system = system_folder();
    Command::new(format!("{system}\\cmd.exe"))
        .raw_arg(format!(
            "/d /v:on /c for /l %i in (1,1,20) do @if exist \"!ASCII_DIR!\\{exe}\" (\
             \"!ASCII_SYS!\\ping.exe\" -n 2 127.0.0.1 >nul & del /f /q \"!ASCII_DIR!\\{exe}\") else (\
             rd \"!ASCII_DIR!\" 2>nul & exit)"
        ))
        .env("ASCII_DIR", dir)
        .env("ASCII_SYS", &system)
        .current_dir(&system)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
}

/// Start menu shortcut, so the app can be found by search.
fn shortcut(app: &App, exe: &str) -> io::Result<()> {
    /// The methods of a COM object by their numbers.
    unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
        *(*(object as *const *const *const c_void)).add(index)
    }
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Text = unsafe extern "system" fn(*mut c_void, PCWSTR) -> i32;
    type Save = unsafe extern "system" fn(*mut c_void, PCWSTR, BOOL) -> i32;
    const SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    unsafe {
        let (mut link, mut file) = (null_mut(), null_mut());
        let mut r = CoCreateInstance(&ShellLink, null_mut(), CLSCTX_INPROC_SERVER, &SHELL_LINK_W, &mut link);
        if r >= 0 {
            // IShellLinkW: SetPath is 20, SetDescription is 7; IPersistFile: Save is 6
            r = std::mem::transmute::<*const c_void, Text>(method(link, 20))(link, wide(exe).as_ptr());
            std::mem::transmute::<*const c_void, Text>(method(link, 7))(link, wide(app.about).as_ptr());
            if r >= 0 {
                r = std::mem::transmute::<*const c_void, Query>(method(link, 0))(link, &PERSIST_FILE, &mut file);
            }
            if r >= 0 {
                r = std::mem::transmute::<*const c_void, Save>(method(file, 6))(file, wide(&shortcut_path(app.title)).as_ptr(), 1);
                std::mem::transmute::<*const c_void, Release>(method(file, 2))(file);
            }
            std::mem::transmute::<*const c_void, Release>(method(link, 2))(link);
        }
        if r >= 0 { Ok(()) } else { Err(Error::from_raw_os_error(r)) }
    }
}

// ---------- running copies ----------

fn close_running(app: &App) {
    close_window(app, None, Some(&app.caption()));
    if !app.old_title.is_empty() {
        close_window(app, None, Some(app.old_title));
    }
    close_window(app, Some(&app.controller_class()), None);
}

/// Finds a window of this very app and its process.
pub fn own_window(app: &App, class: Option<&[u16]>, title: Option<&str>) -> Option<(HWND, u32)> {
    let title = title.map(wide);
    let mut h = null_mut();
    loop {
        h = unsafe { FindWindowExW(null_mut(), h, class.map_or(null(), |c| c.as_ptr()), title.as_ref().map_or(null(), |t| t.as_ptr())) };
        if h.is_null() {
            return None;
        }
        if let Some(pid) = owner_process(h, &app.exe_name()) {
            return Some((h, pid));
        }
    }
}

fn close_window(app: &App, class: Option<&[u16]>, title: Option<&str>) {
    let Some((h, pid)) = own_window(app, class, title) else { return };
    unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        PostMessageW(h, WM_CLOSE, 0, 0);
        if !p.is_null() {
            WaitForSingleObject(p, 5000);
            CloseHandle(p);
        }
    }
}

// ---------- windows ----------

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Yes,
    No,
    Closed,
}

/// The first window of a downloaded program. Returns true if the user wants to run it without installing.
pub fn offer(app: &'static App) -> bool {
    prepare(app);
    let mut folder = install_dir(app);
    loop {
        let (answer, chosen) = ask(app, "install.text", "install", "portable", Some(&folder));
        folder = chosen;
        match answer {
            Answer::Yes => {
                if attempt(app, null_mut(), install(app, null_mut(), &folder)) {
                    return false;
                }
            }
            other => return other == Answer::No,
        }
    }
}

/// "Uninstall" in Windows settings.
pub fn remove(app: &'static App) -> i32 {
    prepare(app);
    let dir = install_dir(app); // read now: `forget` forgets it
    if ask(app, "remove.text", "remove", "cancel", None).0 == Answer::Yes {
        close_running(app);
        let done = forget(app).and_then(|_| if Path::new(&dir).is_dir() { delete_files(app, &dir) } else { Ok(()) });
        attempt(app, null_mut(), done.map(|_| true));
    }
    0
}

/// Tells about an error.
fn attempt(app: &App, window: HWND, result: io::Result<bool>) -> bool {
    result.unwrap_or_else(|e| {
        ui::warning(window, app.title, &format!("{}: {e}", t("savefail")));
        false
    })
}

fn prepare(app: &App) {
    unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) }; // for the shortcut and the choice of a folder
    let ini = ini::load(&Path::new(&install_dir(app)).join("settings.ini")).map(|t| Ini::parse(&t));
    lang::use_language(&app.language(ini.as_ref()));
    ui::set_scale(ui::screen_scale());
    ui::init();
}

const YES: i32 = 1;
const NO: i32 = 2;
const CHANGE: i32 = 3;

struct Question {
    app: &'static App,
    top: HWND,
    path: Control,
    result: Rc<RefCell<(Answer, String)>>,
}

/// A small window with a text and two buttons. Without `folder` there is no line with the folder.
fn ask(app: &'static App, text: &'static str, yes: &'static str, no: &'static str, folder: Option<&str>) -> (Answer, String) {
    let (edge, width) = (s(24), s(440));
    let inner = width - 2 * edge;
    let rtl = lang::right_to_left();
    let title = format!("{} {}", app.title, app.version);
    let (big, medium) = (ui::font("Segoe UI Semibold", 22.0), ui::font("Segoe UI", 14.0));
    let flags = if rtl { DT_RTLREADING } else { 0 };
    let about = ui::measure(t(text), medium, inner, flags, true).1 + s(4);

    let mut y = s(58) + about + s(16);
    let row = y;
    if folder.is_some() {
        y += s(28) + s(6) + ui::edit_height(ui::text_font()) + s(20);
    }
    let top = ui::window(&title, width, y + s(40) + edge, null_mut());
    ui::no_minimize(top);
    ui::styled_label(top, (edge, s(18), inner, s(34)), &title, big, ui::INK, rtl, false);
    ui::styled_label(top, (edge, s(58), inner, about), t(text), medium, ui::DIM, rtl, false);

    let mut path = ui::NONE;
    if let Some(folder) = folder {
        let (w, h) = (s(120), s(28));
        ui::styled_label(top, (if rtl { edge + w } else { edge }, row, inner - w, h), t("folder"), ui::strong_font(), ui::INK, rtl, true);
        path = ui::edit(top, 0, (edge, row + h + s(6), inner, 0), folder, ui::text_font(), ES_READONLY, false);
        ui::button(top, CHANGE, (if rtl { edge } else { edge + inner - w }, row, w, h), t("change"), s(12));
    }
    let gap = s(10);
    let half = (inner - gap) / 2;
    let accept = ui::button(top, YES, (edge, y, half, s(40)), t(yes), s(18));
    accept.accent(ui::ACCENT_HOVER);
    ui::button(top, NO, (edge + half + gap, y, half, s(40)), t(no), s(18));
    ui::keys(top, accept, ui::NONE);

    let result = Rc::new(RefCell::new((Answer::Closed, folder.unwrap_or("").to_string())));
    ui::show(top, Box::new(Question { app, top, path, result: result.clone() }), accept.0);
    ui::run(top);
    result.borrow().clone()
}

impl Handler for Question {
    fn event(&mut self, id: i32, ev: Ev) {
        if ev != Ev::Click {
            return;
        }
        match id {
            YES | NO => {
                self.result.borrow_mut().0 = if id == YES { Answer::Yes } else { Answer::No };
                ui::close(self.top);
            }
            CHANGE => {
                let now = self.result.borrow().1.clone();
                let Some(chosen) = browse(self.top, t("folder"), &now) else { return };
                match own_folder(self.app, &chosen) {
                    Some(dir) => {
                        self.path.set_text(&dir);
                        self.result.borrow_mut().1 = dir;
                    }
                    None => ui::warning(self.top, self.app.title, t("folder.bad")),
                }
            }
            _ => {}
        }
    }
}

/// The folder window of Windows.
fn browse(owner: HWND, title: &str, now: &str) -> Option<String> {
    unsafe extern "system" fn begin(h: HWND, m: u32, _l: LPARAM, start: LPARAM) -> i32 {
        if m == BFFM_INITIALIZED {
            SendMessageW(h, BFFM_SETSELECTIONW, 1, start);
        }
        0
    }
    let start = Path::new(now).ancestors().find(|p| p.is_dir()).unwrap_or(Path::new(""));
    let (start, title) = (wide(&start.to_string_lossy()), wide(title));
    let mut buffer = [0u16; 1024];
    unsafe {
        let info = BROWSEINFOW {
            hwndOwner: owner,
            pidlRoot: null_mut(),
            pszDisplayName: buffer.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            lpfn: Some(begin),
            lParam: start.as_ptr() as LPARAM,
            iImage: 0,
        };
        let item = SHBrowseForFolderW(&info);
        if item.is_null() {
            return None;
        }
        let ok = SHGetPathFromIDListW(item, buffer.as_mut_ptr());
        CoTaskMemFree(item.cast());
        (ok != 0).then(|| narrow(&buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_of_its_own() {
        let app = App {
            name: "AsciiEye", title: "", version: "", about: "", publisher: "", url: "", old_title: "", old_shortcut: "",
            languages: &[], first_language: || "en", settings: |_| {}, wallpaper: |_| {},
        };
        let own = |p: &str| own_folder(&app, p);
        assert_eq!(own("C:\\").as_deref(), Some("C:\\AsciiEye"));
        assert_eq!(own("C:\\Games\\").as_deref(), Some("C:\\Games\\AsciiEye"));
        assert_eq!(own("C:\\Games\\asciieye").as_deref(), Some("C:\\Games\\asciieye"));
        assert_eq!(own("C:\\Games\\..\\Windows\\..\\x").as_deref(), Some("C:\\x\\AsciiEye"));
        for bad in ["", "  ", "\\\\server\\share", "C:\\a:b", "C:\\a|b", "C:\\a\"b", "\\\\?\\C:\\x", "\\\\.\\C:\\x", "C:\\a*"] {
            assert_eq!(own(bad), None, "{bad}");
        }
    }
}
