//! What the exe does when it starts, and the wallpaper itself: a window behind the desktop icons on every monitor.

use crate::ini::{self, Ini};
use crate::lang::{self, t};
use crate::setup;
use crate::win::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::time::Instant;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Power::RegisterPowerSettingNotification;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Shell::*;

/// What makes one program different from the other.
pub struct App {
    /// Name of the exe, the folder and the registry entries.
    pub name: &'static str,
    pub title: &'static str,
    pub version: &'static str,
    /// Hint of the Start menu shortcut.
    pub about: &'static str,
    pub publisher: &'static str,
    pub url: &'static str,
    /// Window title and shortcut of the very first version, which had other names.
    pub old_title: &'static str,
    pub old_shortcut: &'static str,
    pub languages: lang::Files,
    /// The language for somebody who has not chosen one yet.
    pub first_language: fn() -> &'static str,
    /// Opens the settings window and returns when it is closed.
    pub settings: fn(&'static App),
    /// Shows the wallpaper until the exit.
    pub wallpaper: fn(&'static App),
}

const SETTINGS: &str = "--settings";
const WM_TRAY: u32 = WM_APP + 1;
const WM_RELOAD: u32 = WM_APP + 2;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);

impl App {
    /// The language in the settings, or the first one.
    pub fn language(&self, settings: Option<&Ini>) -> String {
        settings.and_then(|i| i.get("language")).filter(|l| lang::exists(l)).unwrap_or_else(|| (self.first_language)()).to_string()
    }

    /// Title of the settings window.
    pub fn caption(&self) -> String {
        self.title.to_string()
    }

    pub(crate) fn controller_class(&self) -> Vec<u16> {
        wide(&format!("{}Controller", self.name))
    }

    pub(crate) fn exe_name(&self) -> String {
        format!("{}.exe", self.name)
    }

    fn controller(&self) -> HWND {
        unsafe { FindWindowW(self.controller_class().as_ptr(), null()) }
    }

    /// The settings have been saved: the wallpaper reads them again.
    pub fn notify_wallpaper(&self) {
        let h = self.controller();
        if !h.is_null() {
            unsafe { PostMessageW(h, WM_RELOAD, 0, 0) };
        }
    }
}

/// Opens the list of startup apps of Task Manager.
pub fn open_startup_apps() {
    open(&format!("{}\\taskmgr.exe", system_folder()), "/0 /startup");
}

fn start(arguments: &str) {
    open(&ini::exe().to_string_lossy(), arguments);
}

/// A name that only one running copy can own.
struct Single(HANDLE);

impl Single {
    fn new(app: &App, name: &str) -> Option<Single> {
        unsafe {
            let h = CreateMutexW(null(), 1, wide(&format!("Local\\{}.{name}", app.name)).as_ptr());
            if h.is_null() {
                return None;
            }
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let single = Single(h);
            (!taken).then_some(single)
        }
    }
}

impl Drop for Single {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub fn main(app: &'static App) -> i32 {
    only_system_dlls();
    lang::init(app.languages);
    let mut args = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    let mode = args.next().unwrap_or_default().to_lowercase();
    match mode.as_str() {
        "--install" => return setup::install_quietly(app, args.next()),
        "--uninstall" => return setup::uninstall(app),
        "--remove" => return setup::remove(app),
        "--background" => {
            // wallpaper only, this is how startup runs it
            if let Some(_only) = Single::new(app, "SingleInstance") {
                (app.wallpaper)(app);
            }
            return 0;
        }
        _ => {}
    }

    // a freshly downloaded program offers to install itself; a settings file next to it means it is used without that
    if mode != SETTINGS && !setup::installed(app) && !ini::path().exists() {
        if setup::offer(app) {
            start(SETTINGS);
        }
        return 0;
    }

    // normal start: the settings window, plus the wallpaper if it is not running yet
    if app.controller().is_null() {
        start("--background");
    }
    if let Some(_only) = Single::new(app, "Settings") {
        (app.settings)(app);
    } else if let Some((h, _)) = setup::own_window(app, None, Some(&app.caption())) {
        unsafe {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }
    0
}

// ---------- the wallpaper ----------

/// The window of a picture and its place on the screen.
#[derive(Clone, Copy)]
pub struct Place {
    pub window: HWND,
    pub area: RECT,
    /// The monitor without the taskbar.
    pub work: RECT,
}

impl Place {
    pub fn width(&self) -> i32 {
        self.area.right - self.area.left
    }

    pub fn height(&self) -> i32 {
        self.area.bottom - self.area.top
    }
}

/// What a frame needs to know.
pub struct Tick {
    /// Seconds since the start, and since the previous frame.
    pub now: f64,
    pub step: f32,
    pub cursor: Option<POINT>,
    /// A mouse button has just been pressed.
    pub click: bool,
}

/// The moving picture on one monitor.
pub trait Picture: Sized + 'static {
    /// The settings in the form the pictures need; shared by all monitors.
    type Look;

    /// Reads settings.ini.
    fn look(settings: Option<&Ini>) -> Self::Look;

    /// Both looks fit the same picture; otherwise it has to be created again.
    fn same(a: &Self::Look, b: &Self::Look) -> bool;

    /// The picture reacts to clicks, so the mouse buttons have to be watched.
    fn clicks(look: &Self::Look) -> bool;

    /// None if the place is too small or there is no memory. `cell` is the height of a character, 0 for a whole screen.
    fn create(place: Place, look: &Self::Look, cell: i32) -> Option<Self>;

    /// Goes on from where the previous picture of the same window was.
    fn go_on(&mut self, _old: &Self) {}

    fn place(&self) -> Place;

    /// The screen does not show the current settings yet.
    fn stale(&self) -> bool;

    /// The settings have changed: a frame is needed even if the wallpaper is paused or covered.
    fn invalidate(&mut self, look: &Self::Look);

    /// Draws a frame and says how many seconds may pass until the next one.
    fn frame(&mut self, look: &Self::Look, tick: &Tick) -> f64;

    /// The last frame once more.
    fn paint_all(&self, dc: HDC);
}

struct Screen<P> {
    picture: P,
    covered: bool,
    /// A new window stays invisible until its first frame is ready.
    shown: bool,
}

struct Host<P: Picture> {
    app: &'static App,
    look: RefCell<P::Look>,
    screens: RefCell<Vec<Screen<P>>>,
    /// Windows that go away as soon as the new ones show a picture.
    old: RefCell<Vec<HWND>>,
    controller: Cell<HWND>,
    taskbar_created: u32,
    paused: Cell<bool>,
    locked: Cell<bool>,
    display_off: Cell<bool>,
    rebuild: Cell<bool>,
    reload: Cell<bool>,
    /// Windows asked to draw a screen while it was being drawn.
    missed: Cell<bool>,
    quit: Cell<bool>,
}

/// The whole life of the wallpaper process.
pub fn wallpaper<P: Picture>(app: &'static App) {
    Host::<P>::read(app, |ini| {
        let host = Host::<P> {
            app,
            look: RefCell::new(P::look(ini)),
            screens: RefCell::new(Vec::new()),
            old: RefCell::new(Vec::new()),
            controller: Cell::new(null_mut()),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            paused: Cell::new(false),
            locked: Cell::new(false),
            display_off: Cell::new(false),
            rebuild: Cell::new(true),
            reload: Cell::new(false),
            missed: Cell::new(false),
            quit: Cell::new(false),
        };
        unsafe { host.run() };
    });
}

impl<P: Picture> Host<P> {
    /// Reads the settings and switches the language.
    fn read<R>(app: &App, f: impl FnOnce(Option<&Ini>) -> R) -> R {
        let ini = ini::load(&ini::path()).map(|t| Ini::parse(&t));
        lang::use_language(&app.language(ini.as_ref()));
        f(ini.as_ref())
    }

    fn wall_class(&self) -> Vec<u16> {
        wide(&format!("{}Wallpaper", self.app.name))
    }

    unsafe fn run(&self) {
        fair_share();
        let class = self.app.controller_class();
        for (name, procedure) in [(&class, controller_proc::<P> as unsafe extern "system" fn(_, _, _, _) -> _), (&self.wall_class(), wall_proc::<P>)] {
            let mut c: WNDCLASSEXW = std::mem::zeroed();
            c.cbSize = size_of::<WNDCLASSEXW>() as u32;
            c.lpfnWndProc = Some(procedure);
            c.hInstance = instance();
            c.lpszClassName = name.as_ptr();
            RegisterClassExW(&c);
        }
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance(), null());
        self.controller.set(h);
        SetWindowLongPtrW(h, GWLP_USERDATA, self as *const Self as isize);
        wts::WTSRegisterSessionNotification(h, 0);
        RegisterPowerSettingNotification(h, &DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        self.tray(NIM_ADD);

        let mut timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
        if timer.is_null() {
            timer = CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS);
        }
        let clock = Instant::now();
        let (mut last, mut next, mut next_cover) = (0f64, 0f64, 0f64);
        let mut mouse_down = false;
        let mut m: MSG = std::mem::zeroed();
        loop {
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message == WM_QUIT {
                    self.quit.set(true);
                    break;
                }
                DispatchMessageW(&m);
            }
            if self.quit.get() {
                break;
            }

            let now = clock.elapsed().as_secs_f64();
            let reloaded = self.reload.replace(false);
            if reloaded {
                self.reload_settings();
            }
            if now >= next || reloaded {
                if self.rebuild.replace(false) {
                    self.build();
                }
                let look = self.look.borrow();
                let mut screens = self.screens.borrow_mut();
                if self.missed.replace(false) {
                    screens.iter_mut().for_each(|s| s.picture.invalidate(&look));
                }
                let stale = screens.iter().any(|s| s.picture.stale());
                // a paused picture still shows new settings
                let stopped = self.paused.get() && !stale || self.locked.get() || self.display_off.get() || screens.is_empty();
                let mut delay = 1.0;
                if !stopped {
                    if now >= next_cover {
                        find_covered(&mut screens);
                        next_cover = now + 0.4;
                    }
                    let tick = Tick {
                        now,
                        step: (now - last).min(0.1) as f32,
                        cursor: cursor(),
                        click: P::clicks(&look) && mouse_pressed(&mut mouse_down),
                    };
                    delay = 0.4;
                    for s in screens.iter_mut() {
                        // a covered screen is drawn once after a change
                        if !s.covered || s.picture.stale() {
                            delay = s.picture.frame(&look, &tick).min(delay);
                        }
                        if !s.shown {
                            GdiFlush();
                            SetLayeredWindowAttributes(s.picture.place().window, 0, 255, LWA_ALPHA);
                            s.shown = true;
                        }
                    }
                    self.drop_old();
                }
                last = now;
                next = (next + delay).max(now + delay * 0.5).min(now + delay);
            }

            let due = -(((next - clock.elapsed().as_secs_f64()) * 1e7) as i64).max(1);
            SetWaitableTimer(timer, &due, 0, None, null(), 0);
            MsgWaitForMultipleObjectsEx(1, &timer, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }

        self.clear();
        self.tray(NIM_DELETE);
        DestroyWindow(h);
        CloseHandle(timer);
    }

    fn clear(&self) {
        let screens = self.screens.take();
        self.old.borrow_mut().extend(screens.iter().map(|s| s.picture.place().window));
        self.drop_old();
    }

    fn drop_old(&self) {
        for h in self.old.take() {
            unsafe { DestroyWindow(h) };
        }
    }

    /// A window on every monitor. Windows and other programs often ask for this when nothing has changed at all,
    /// so a window that still fits stays: without it the picture of Windows itself would flash.
    unsafe fn build(&self) {
        // Explorer may be not ready yet; TaskbarCreated will follow
        let Some((parent, above)) = desktop() else { return self.clear() };
        let mut monitors: Vec<(RECT, RECT)> = Vec::new();
        EnumDisplayMonitors(null_mut(), null(), Some(add_monitor), &raw mut monitors as LPARAM);
        let class = self.wall_class();
        let look = self.look.borrow();
        let mut before = self.screens.take();
        let mut screens = Vec::new();
        for (area, work) in monitors {
            let fits = |p: Place| same_rect(&p.area, &area) && IsWindow(p.window) != 0 && GetParent(p.window) == parent;
            if let Some(i) = before.iter().position(|s| fits(s.picture.place())) {
                let mut s = before.swap_remove(i);
                let place = s.picture.place();
                // another size of the taskbar: a new picture in the same window
                if !same_rect(&place.work, &work)
                    && let Some(mut fresh) = P::create(Place { work, ..place }, &look, 0)
                {
                    fresh.go_on(&s.picture);
                    s.picture = fresh;
                }
                screens.push(s);
                continue;
            }
            let mut p = POINT { x: area.left, y: area.top };
            ScreenToClient(parent, &mut p);
            // WS_EX_LAYERED is required: since Windows 11 24H2 the desktop window has no GDI surface of its own
            let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE, class.as_ptr(), null(), WS_CHILD | WS_CLIPSIBLINGS,
                p.x, p.y, area.right - area.left, area.bottom - area.top, parent, null_mut(), instance(), null());
            if h.is_null() {
                continue;
            }
            SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA);
            let Some(picture) = P::create(Place { window: h, area, work }, &look, 0) else {
                DestroyWindow(h);
                continue;
            };
            SetWindowLongPtrW(h, GWLP_USERDATA, self as *const Self as isize);
            screens.push(Screen { picture, covered: false, shown: false });
        }
        let ours: Vec<HWND> = screens.iter().map(|s| s.picture.place().window).collect();
        self.old.borrow_mut().extend(before.iter().map(|s| s.picture.place().window));
        self.screens.replace(screens);
        if ours.is_empty() {
            self.drop_old();
        }
        for &h in &ours {
            if IsWindowVisible(h) == 0 || !stands_under(h, above, &ours) {
                SetWindowPos(h, above, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    /// New pictures appear in the same windows, so nothing flashes.
    fn reload_settings(&self) {
        let look = Self::read(self.app, |ini| P::look(ini));
        let same = P::same(&look, &self.look.borrow());
        for s in self.screens.borrow_mut().iter_mut() {
            match if same { None } else { P::create(s.picture.place(), &look, 0) } {
                Some(mut fresh) => {
                    fresh.go_on(&s.picture);
                    s.picture = fresh;
                }
                // also without memory for a new one: the old picture stays, in the new colours
                None => s.picture.invalidate(&look),
            }
        }
        self.look.replace(look);
    }

    unsafe fn tray(&self, what: NOTIFY_ICON_MESSAGE) {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = self.controller.get();
        n.uID = 1;
        n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        n.uCallbackMessage = WM_TRAY;
        n.hIcon = LoadIconW(instance(), 32512 as PCWSTR);
        let tip = wide(self.app.title);
        n.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(what, &n);
    }

    unsafe fn menu(&self) {
        let h = self.controller.get();
        let menu = CreatePopupMenu();
        let pause = if self.paused.get() { "resume" } else { "pause" };
        for (id, text) in [(4, "settings"), (1, pause), (2, "startup"), (0, ""), (3, "exit")] {
            if id == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            } else {
                AppendMenuW(menu, MF_STRING, id, wide(t(text)).as_ptr());
            }
        }
        let p = cursor().unwrap_or(POINT { x: 0, y: 0 });
        SetForegroundWindow(h);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN, p.x, p.y, 0, h, null());
        DestroyMenu(menu);
        match chosen {
            1 => self.paused.set(!self.paused.get()),
            2 => open_startup_apps(),
            3 => self.quit.set(true),
            4 => start(SETTINGS),
            _ => {}
        }
    }
}

fn same_rect(a: &RECT, b: &RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

/// Nothing but our own windows is between this one and the icons.
unsafe fn stands_under(h: HWND, above: HWND, ours: &[HWND]) -> bool {
    let mut next = GetWindow(h, GW_HWNDPREV);
    while ours.contains(&next) {
        next = GetWindow(next, GW_HWNDPREV);
    }
    next == above
}

unsafe extern "system" fn add_monitor(m: HMONITOR, _dc: HDC, r: *mut RECT, l: LPARAM) -> BOOL {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    let work = if GetMonitorInfoW(m, &mut info) != 0 { info.rcWork } else { *r };
    (*(l as *mut Vec<(RECT, RECT)>)).push((*r, work));
    1
}

unsafe extern "system" fn wall_proc<P: Picture>(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            if let Some(host) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Host<P>).as_ref() {
                match host.screens.try_borrow() {
                    // a stale one is about to paint itself
                    Ok(screens) => screens.iter().filter(|s| s.picture.place().window == h && !s.picture.stale()).for_each(|s| s.picture.paint_all(dc)),
                    Err(_) => host.missed.set(true),
                }
            }
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe extern "system" fn controller_proc<P: Picture>(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(host) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Host<P>).as_ref() else { return DefWindowProcW(h, m, w, l) };
    if m == host.taskbar_created && m != 0 {
        host.tray(NIM_ADD);
        host.rebuild.set(true);
        return 0;
    }
    match m {
        WM_DISPLAYCHANGE => host.rebuild.set(true),
        WM_CLOSE => {
            host.quit.set(true);
            return 0;
        }
        WM_ENDSESSION => {
            if w != 0 {
                host.quit.set(true);
            }
            return 0;
        }
        WM_WTSSESSION_CHANGE => match w {
            7 => host.locked.set(true),
            8 => host.locked.set(false),
            _ => {}
        },
        WM_POWERBROADCAST => {
            if w as u32 == PBT_POWERSETTINGCHANGE
                && let Some(on) = display_state(l)
            {
                host.display_off.set(!on);
            }
            return 1;
        }
        WM_RELOAD => {
            host.reload.set(true); // shown at once, without waiting for the next frame
            return 0;
        }
        WM_TRAY => {
            match (l & 0xFFFF) as u32 {
                WM_LBUTTONUP => start(SETTINGS),
                WM_RBUTTONUP => host.menu(),
                _ => {}
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

/// Is the display on? Any program can send the message with a wrong address; this read fails instead of crashing.
unsafe fn display_state(address: LPARAM) -> Option<bool> {
    #[repr(C)]
    struct Setting {
        id: GUID,
        length: u32,
        value: u32,
    }
    let mut s: Setting = std::mem::zeroed();
    let mut done = 0;
    let ok = ReadProcessMemory(GetCurrentProcess(), address as *const c_void, (&raw mut s).cast(), size_of::<Setting>(), &mut done);
    let same = (s.id.data1, s.id.data2, s.id.data3, s.id.data4) == (DISPLAY_STATE.data1, DISPLAY_STATE.data2, DISPLAY_STATE.data3, DISPLAY_STATE.data4);
    (ok != 0 && same).then_some(s.value != 0)
}

/// Where the pointer is, if Windows tells it.
pub fn cursor() -> Option<POINT> {
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}

/// The left or the right mouse button has been pressed since the last call. Nothing but these two buttons is ever read.
pub fn mouse_pressed(was_down: &mut bool) -> bool {
    let state = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) | GetAsyncKeyState(VK_RBUTTON as i32) } as u16;
    let down = state & 0x8000 != 0;
    let pressed = state & 1 != 0 || down && !*was_down;
    *was_down = down;
    pressed
}

/// Normal priority on any core. With a low one, or kept to the efficient cores, the wallpaper gets no time at all and
/// freezes as soon as another program loads those cores. It is the small work per frame that keeps it light.
unsafe fn fair_share() {
    let p = GetCurrentProcess();
    SetPriorityClass(p, NORMAL_PRIORITY_CLASS); // it may have inherited a lower one from whoever started it
    let s = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    SetProcessInformation(p, ProcessPowerThrottling, (&raw const s).cast(), size_of_val(&s) as u32);
}

/// The place between the picture of the desktop and its icons: the parent window and the one to stand under.
unsafe fn desktop() -> Option<(HWND, HWND)> {
    let progman = FindWindowW(w!("Progman"), null());
    if progman.is_null() {
        return None;
    }
    let mut result = 0;
    SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000, &mut result);

    // since Windows 11 24H2 the icons stay inside Progman
    let view = FindWindowExW(progman, null_mut(), w!("SHELLDLL_DefView"), null());
    if !view.is_null() {
        return Some((progman, view));
    }
    // older versions: a separate WorkerW behind the icons
    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> BOOL {
        if FindWindowExW(h, null_mut(), w!("SHELLDLL_DefView"), null()).is_null() {
            return 1;
        }
        *(l as *mut HWND) = FindWindowExW(null_mut(), h, w!("WorkerW"), null());
        0
    }
    let mut found: HWND = null_mut();
    EnumWindows(Some(visit), &raw mut found as LPARAM);
    (!found.is_null()).then_some((found, null_mut()))
}

// ---------- monitors covered by a window ----------

/// Finds monitors fully covered by a game or a maximized window; they are not drawn.
fn find_covered<P: Picture>(screens: &mut [Screen<P>]) {
    let mut list: Vec<(RECT, bool)> = screens.iter().map(|s| (s.picture.place().work, false)).collect();
    unsafe { EnumWindows(Some(visit_window), &raw mut list as LPARAM) };
    for (s, l) in screens.iter_mut().zip(list) {
        s.covered = l.1;
    }
}

unsafe extern "system" fn visit_window(h: HWND, l: LPARAM) -> BOOL {
    let list = &mut *(l as *mut Vec<(RECT, bool)>);
    if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
        return 1;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    for (work, covered) in list.iter_mut() {
        if *covered || r.left > work.left || r.right < work.right || r.top > work.top || r.bottom < work.bottom {
            continue;
        }
        if !opaque(h) {
            return 1;
        }
        *covered = true;
    }
    list.iter().any(|x| !x.1) as BOOL
}

unsafe fn opaque(h: HWND) -> bool {
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    let desktop = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW;
    if ex & WS_EX_TRANSPARENT != 0 || ex & desktop == desktop || h == GetShellWindow() {
        return false; // overlays and the desktop itself
    }
    let mut cloaked = 0u32;
    if dwm::DwmGetWindowAttribute(h, 14, (&raw mut cloaked).cast(), 4) == 0 && cloaked != 0 {
        return false;
    }
    if ex & WS_EX_LAYERED != 0 {
        let (mut key, mut alpha, mut flags) = (0, 0, 0);
        if GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags) == 0 || flags & LWA_COLORKEY != 0 || flags & LWA_ALPHA != 0 && alpha < 255 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::{GetPriorityClass, GetProcessInformation, IDLE_PRIORITY_CLASS};

    /// Other programs must not be able to stop the wallpaper by keeping the processor busy.
    #[test]
    fn never_waits_for_idle_cores() {
        unsafe {
            let p = GetCurrentProcess();
            SetPriorityClass(p, IDLE_PRIORITY_CLASS);
            fair_share();
            assert_eq!(GetPriorityClass(p), NORMAL_PRIORITY_CLASS);
            let mut s = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: 0, StateMask: 0 };
            assert_ne!(GetProcessInformation(p, ProcessPowerThrottling, (&raw mut s).cast(), size_of_val(&s) as u32), 0);
            assert_eq!((s.ControlMask, s.StateMask), (PROCESS_POWER_THROTTLING_EXECUTION_SPEED, 0));
        }
    }
}
