//! Windows and controls in the dark style of the programs, over plain Windows controls.
//!
//! What happens in a control is put into a queue and handed to the window's `Handler` a moment later, never in the
//! middle of another call. So a handler may freely change or destroy the controls, even the one that was clicked.

use crate::gdip::{self, Graphics, Pen, rect};
use crate::lang;
use crate::math::round;
use crate::win::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const BACK: i32 = 0x111017;
pub const CARD: i32 = 0x211F2B;
pub const LINE: i32 = 0x3E3B4E;
pub const INK: i32 = 0xECE9F5;
pub const DIM: i32 = 0xA09BB2;
pub const ACCENT: i32 = 0x5C4ABE;
pub const ACCENT_HOVER: i32 = 0x6C5AD2;
pub const HOVER: i32 = 0x302D3E;
const SLIDER_ON: i32 = 0x846EF5;
const FOCUS_LINE: i32 = 0x797494;

const WM_EVENTS: u32 = WM_APP + 100;

// ---------- sizes and fonts ----------

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static FONTS: RefCell<Vec<(&str, bool, i32, HFONT)>> = const { RefCell::new(Vec::new()) };
    static QUEUE: RefCell<VecDeque<(HWND, HWND, i32, Ev)>> = const { RefCell::new(VecDeque::new()) };
    static CUES: Cell<bool> = const { Cell::new(false) };      // the keyboard is in use, so the focus is shown
    static BUBBLE: Cell<HWND> = const { Cell::new(null_mut()) };
    static MISSED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // areas to draw when their handler is free again
    static CARD_BRUSH: Brush = Brush::new(CARD);
}

pub fn set_scale(scale: f32) {
    SCALE.set(scale);
}

pub fn scale() -> f32 {
    SCALE.get()
}

/// A length in the units of the layout to pixels.
pub fn s(v: i32) -> i32 {
    round((v as f32 * scale()) as f64)
}

/// How large the user wants everything: 1 is 96 points per inch.
pub fn screen_scale() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(null_mut(), dc);
        dpi as f32 / 96.0
    }
}

/// The monitor with the pointer, without the taskbar.
pub fn work_area(primary: bool) -> RECT {
    unsafe {
        let p = if primary { POINT { x: 0, y: 0 } } else { cursor().unwrap_or(POINT { x: 0, y: 0 }) };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut info);
        info.rcWork
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Font {
    pub face: &'static str,
    pub px: f32,
    pub bold: bool,
}

pub fn font(face: &'static str, size: f32) -> Font {
    Font { face, px: size * scale(), bold: false }
}

pub fn text_font() -> Font {
    font("Segoe UI", 12.7)
}

pub fn strong_font() -> Font {
    font("Segoe UI Semibold", 13.3)
}

pub fn chip_font() -> Font {
    Font { bold: true, ..font("Segoe UI", 11.0) }
}

impl Font {
    /// Fonts are kept until the end: there are only a few.
    fn handle(self) -> HFONT {
        self.of_height(-(self.px.ceil() as i32))
    }

    /// The font for the controls of Windows, which draw their text themselves.
    fn native(self) -> HFONT {
        self.of_height(-((self.px + 0.5) as i32))
    }

    /// Height of a line by the tables of the font.
    fn line(self) -> i32 {
        let units = if self.face == "Consolas" { 2398.0 } else { 2724.0 };
        (self.px * units / 2048.0).ceil() as i32
    }

    fn of_height(self, height: i32) -> HFONT {
        FONTS.with_borrow_mut(|list| {
            if let Some(f) = list.iter().find(|f| (f.0, f.1, f.2) == (self.face, self.bold, height)) {
                return f.3;
            }
            let weight = if self.bold { 700 } else { 400 };
            let h = unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 0, 0, wide(self.face).as_ptr()) };
            list.push((self.face, self.bold, height, h));
            h
        })
    }

    /// A smaller font if the text does not fit: translations differ a lot in length.
    pub fn fit(mut self, text: &str, width: i32) -> Font {
        while self.px > 8.0 * scale() && measure(text, self, 0, 0, true).0 > width {
            self.px -= 0.5;
        }
        self
    }
}

/// Draws a text with the usual distance from the edges (`pad`) or without it. Gives the size with DT_CALCRECT.
fn draw_text(dc: HDC, text: &str, font: Font, r: RECT, color: i32, flags: u32, pad: bool) -> (i32, i32) {
    let mut buffer = wide(text); // the zero at the end matters: Windows reads it in an empty text
    let length = buffer.len() as i32 - 1;
    let mut r = r;
    unsafe {
        let old = SelectObject(dc, font.handle());
        let mut params = DRAWTEXTPARAMS { cbSize: size_of::<DRAWTEXTPARAMS>() as u32, iTabLength: 0, iLeftMargin: 0, iRightMargin: 0, uiLengthDrawn: 0 };
        if pad {
            let mut m: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(dc, &mut m);
            params.iLeftMargin = (m.tmHeight as f32 / 6.0).ceil() as i32;
            params.iRightMargin = (m.tmHeight as f32 / 6.0 * 1.5).ceil() as i32;
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(color));
        DrawTextExW(dc, buffer.as_mut_ptr(), length, &mut r, flags | DT_NOPREFIX, &params);
        SelectObject(dc, old);
    }
    (r.right - r.left, r.bottom - r.top)
}

/// Draws one line in the middle of the height.
fn one_line(dc: HDC, text: &str, font: Font, mut r: RECT, color: i32, flags: u32, pad: bool) {
    let (all, own) = (r.bottom - r.top, measure(text, font, 0, 0, pad).1);
    if own <= all {
        r.top += all / 2 - own / 2;
    }
    draw_text(dc, text, font, r, color, flags | DT_SINGLELINE, pad);
}

/// Size of a text; a width other than 0 breaks it into lines.
pub fn measure(text: &str, font: Font, width: i32, flags: u32, pad: bool) -> (i32, i32) {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let r = RECT { left: 0, top: 0, right: if width > 0 { width } else { 0 }, bottom: 0 };
        let wrap = if width > 0 { DT_WORDBREAK } else { DT_SINGLELINE };
        let size = draw_text(dc, text, font, r, 0, flags | wrap | DT_CALCRECT, pad);
        DeleteDC(dc);
        size
    }
}

// ---------- windows ----------

/// What has happened in a control.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Click,
    /// A switch or a button of a group has been turned on or off.
    Check(bool),
    /// The cross on a chip, or the Delete key.
    Remove,
    /// The right button or F2 on a chip.
    Rename,
    Value(i32),
    /// The list has been opened, closed, or a line has been chosen in it.
    Open,
    Close,
    Select,
    /// The pointer is on another line of the open list.
    Hover(i32),
    Enter,
    Leave,
    Text,
    Focus,
    /// From the palette and the other small windows.
    Color(i32),
    Done(bool, i32),
    Name(Option<String>),
}

pub trait Handler {
    fn event(&mut self, id: i32, ev: Ev);
    fn timer(&mut self, _id: usize) {}
    fn moved(&mut self) {}
    /// Draws an `area` control.
    fn paint(&mut self, _id: i32, _dc: HDC, _width: i32, _height: i32) {}
    /// The window is being closed by the user.
    fn closing(&mut self) {}
}

struct Top {
    handler: RefCell<Option<Box<dyn Handler>>>,
    accept: Cell<HWND>,
    cancel: Cell<HWND>,
    /// While the window is not active: the control that gets the focus back.
    focus: Cell<HWND>,
}

fn register(name: PCWSTR, procedure: WNDPROC) {
    unsafe {
        let mut c: WNDCLASSEXW = std::mem::zeroed();
        c.cbSize = size_of::<WNDCLASSEXW>() as u32;
        c.lpfnWndProc = procedure;
        c.hInstance = instance();
        c.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        c.lpszClassName = name;
        RegisterClassExW(&c);
    }
}

/// Once, before the first window.
pub fn init() {
    register(w!("AsciiWindow"), Some(top_proc));
    register(w!("AsciiControl"), Some(DefWindowProcW));
    register(w!("AsciiBubble"), Some(bubble_proc));
    std::mem::forget(gdip::Session::new()); // needed for every drawing until the end
}

/// Creates a hidden window in the middle of the screen, or of its owner, which cannot be used while this one is open.
pub fn window(title: &str, width: i32, height: i32, owner: HWND) -> HWND {
    unsafe {
        let mut style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut ex = WS_EX_CONTROLPARENT;
        if owner.is_null() {
            style |= WS_MINIMIZEBOX;
            ex |= WS_EX_APPWINDOW;
        } else {
            ex |= WS_EX_DLGMODALFRAME;
        }
        let mut r = RECT { left: 0, top: 0, right: width, bottom: height };
        AdjustWindowRectEx(&mut r, style, 0, ex);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let mut over = work_area(false);
        if !owner.is_null() {
            GetWindowRect(owner, &mut over);
        }
        let mut x = over.left + (over.right - over.left - w) / 2;
        let mut y = over.top + (over.bottom - over.top - h) / 2;
        if owner.is_null() {
            x = x.max(over.left);
            y = y.max(over.top);
        }
        let handle = CreateWindowExW(ex, w!("AsciiWindow"), wide(title).as_ptr(), style, x, y, w, h, owner, null_mut(), instance(), null());
        let top = Box::new(Top { handler: RefCell::new(None), accept: Cell::new(null_mut()), cancel: Cell::new(null_mut()), focus: Cell::new(null_mut()) });
        SetWindowLongPtrW(handle, GWLP_USERDATA, Box::into_raw(top) as isize);
        let dark: BOOL = 1;
        dwm::DwmSetWindowAttribute(handle, 20, (&raw const dark).cast(), 4);
        if owner.is_null() {
            for (kind, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                let n = GetSystemMetrics(size);
                let icon = LoadImageW(instance(), 32512 as PCWSTR, IMAGE_ICON, n, n, LR_SHARED);
                SendMessageW(handle, WM_SETICON, kind as usize, icon as isize);
            }
        }
        handle
    }
}

/// Gives the window its handler and shows it. `focus` may be null for the first control.
pub fn show(top: HWND, handler: Box<dyn Handler>, focus: HWND) {
    unsafe {
        if let Some(t) = top_data(top) {
            *t.handler.borrow_mut() = Some(handler);
        }
        let owner = GetWindow(top, GW_OWNER);
        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(top, SW_SHOWNORMAL);
        SetForegroundWindow(top);
        SetFocus(if focus.is_null() { GetNextDlgTabItem(top, null_mut(), 0) } else { focus });
    }
}

/// Closes a window of our own. The owner has to come back first, otherwise Windows activates another program.
pub fn close(top: HWND) {
    unsafe {
        let owner = GetWindow(top, GW_OWNER);
        if !owner.is_null() {
            EnableWindow(owner, 1);
            SetActiveWindow(owner);
        }
        DestroyWindow(top);
    }
}

/// Enter presses the first button, Esc the second one.
pub fn keys(top: HWND, accept: Control, cancel: Control) {
    if let Some(t) = top_data(top) {
        t.accept.set(accept.0);
        t.cancel.set(cancel.0);
    }
}

/// Handles messages until the window is closed.
pub fn run(top: HWND) {
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while IsWindow(top) != 0 && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if !key(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}

fn top_data(h: HWND) -> Option<&'static Top> {
    unsafe {
        let mut class = [0u16; 32];
        GetClassNameW(h, class.as_mut_ptr(), 32);
        if narrow(&class) != "AsciiWindow" {
            return None;
        }
        (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Top).as_ref()
    }
}

/// Puts an event into the queue of a window.
pub fn send(top: HWND, control: HWND, id: i32, ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back((top, control, id, ev)));
    unsafe { PostMessageW(top, WM_EVENTS, 0, 0) };
}

fn next_event(top: HWND) -> Option<(HWND, i32, Ev)> {
    QUEUE.with_borrow_mut(|q| {
        let i = q.iter().position(|e| e.0 == top)?;
        q.remove(i).map(|e| (e.1, e.2, e.3))
    })
}

unsafe extern "system" fn top_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Top;
    let Some(top) = p.as_ref() else { return DefWindowProcW(h, m, w, l) };
    if let Some(r) = parent_message(m, w, l) {
        return r;
    }
    let with = |f: &mut dyn FnMut(&mut dyn Handler)| {
        if let Ok(mut guard) = top.handler.try_borrow_mut()
            && let Some(handler) = guard.as_mut()
        {
            f(handler.as_mut());
        }
        if top.handler.try_borrow_mut().is_ok() {
            MISSED.take().iter().for_each(|&c| Control(c).refresh());
        }
    };
    match m {
        WM_EVENTS => {
            // the handler may close the window, and with it goes `top`
            if top.handler.try_borrow_mut().is_ok() {
                while let Some((control, id, ev)) = next_event(h) {
                    if control.is_null() || IsWindow(control) != 0 {
                        with(&mut |x| x.event(id, ev.clone()));
                    }
                }
            }
            0
        }
        WM_ACTIVATE => {
            if w & 0xFFFF == 0 {
                let focus = GetFocus();
                top.focus.set(if IsChild(h, focus) != 0 { focus } else { null_mut() });
            } else if IsChild(h, top.focus.get()) != 0 {
                SetFocus(top.focus.replace(null_mut()));
            } else {
                return DefWindowProcW(h, m, w, l);
            }
            0
        }
        WM_TIMER => {
            with(&mut |x| x.timer(w));
            0
        }
        WM_MOVE => {
            with(&mut |x| x.moved());
            0
        }
        WM_ERASEBKGND => {
            fill_back(h, w as HDC);
            1
        }
        WM_PAINT => {
            ValidateRect(h, null());
            0
        }
        WM_CLOSE => {
            if !top.cancel.get().is_null() {
                click(top.cancel.get());
                return 0;
            }
            with(&mut |x| x.closing());
            close(h);
            0
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            QUEUE.with_borrow_mut(|q| q.retain(|e| e.0 != h));
            // `close` may have been called by the handler itself, so it is freed after that call
            TRASH.with_borrow_mut(|t| t.push(Box::from_raw(p as *mut Top)));
            DefWindowProcW(h, m, w, l)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

thread_local! {
    #[allow(clippy::vec_box)] // their addresses are still in use
    static TRASH: RefCell<Vec<Box<Top>>> = const { RefCell::new(Vec::new()) };
}

fn fill_back(h: HWND, dc: HDC) {
    unsafe {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(h, &mut r);
        Brush::new(BACK).fill(dc, 0, 0, r.right, r.bottom);
    }
}

/// What the standard controls ask their parent.
unsafe fn parent_message(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    match m {
        WM_COMMAND if l != 0 => {
            let control = l as HWND;
            let ev = if is_combo(control) {
                match (w >> 16) as u32 {
                    CBN_DROPDOWN => {
                        if let Some(Kind::Combo { hovered }) = ctl(control).map(|c| &c.kind) {
                            hovered.set(Control(control).selected_line());
                        }
                        Ev::Open
                    }
                    CBN_CLOSEUP => Ev::Close,
                    CBN_SELENDOK => Ev::Select,
                    CBN_SELCHANGE if !Control(control).dropped() => Ev::Select,
                    CBN_SETFOCUS | CBN_KILLFOCUS => {
                        InvalidateRect(control, null(), 0);
                        return Some(0);
                    }
                    _ => return Some(0),
                }
            } else {
                match (w >> 16) as u32 {
                    EN_CHANGE => Ev::Text,
                    EN_SETFOCUS => Ev::Focus,
                    _ => return Some(0),
                }
            };
            emit(control, ev);
            Some(0)
        }
        WM_DRAWITEM => {
            let d = &*(l as *const DRAWITEMSTRUCT);
            if d.CtlType == ODT_COMBOBOX {
                list_line(d);
            }
            Some(1)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => {
            SetTextColor(w as HDC, colorref(INK));
            SetBkColor(w as HDC, colorref(CARD));
            Some(CARD_BRUSH.with(|b| b.0) as LRESULT)
        }
        _ => None,
    }
}

/// Tab, arrows, Enter and Esc. Returns true if the key has done its work.
fn key(m: &MSG) -> bool {
    unsafe {
        if m.message != WM_KEYDOWN {
            return false;
        }
        let h = GetAncestor(m.hwnd, GA_ROOT);
        let Some(top) = top_data(h) else { return false };
        let combo = is_combo(m.hwnd);
        if combo && Control(m.hwnd).dropped() && m.wParam as u16 != VK_TAB {
            return false;
        }
        let kind = ctl(m.hwnd).map(|c| &c.kind);
        let button = matches!(kind, Some(Kind::Push | Kind::Radio | Kind::Toggle | Kind::Tile(_) | Kind::Icon(_) | Kind::Chip { .. } | Kind::Hint(_)));
        match m.wParam as u16 {
            VK_TAB => {
                let from = if m.hwnd == h { null_mut() } else { m.hwnd };
                let next = GetNextDlgTabItem(h, from, (GetKeyState(VK_SHIFT as i32) < 0) as BOOL);
                focus_by_key(next);
            }
            VK_RETURN => match kind {
                Some(Kind::Push | Kind::Icon(_) | Kind::Chip { .. }) => click(m.hwnd),
                _ if !top.accept.get().is_null() => click(top.accept.get()),
                _ => return false,
            },
            VK_ESCAPE if !top.cancel.get().is_null() => click(top.cancel.get()),
            k @ (VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN) if button => neighbour(m.hwnd, matches!(k, VK_RIGHT | VK_DOWN)),
            _ => return false,
        }
        true
    }
}

fn focus_by_key(h: HWND) {
    if h.is_null() {
        return;
    }
    CUES.set(true);
    unsafe {
        SetFocus(h);
        InvalidateRect(h, null(), 0);
        if ctl(h).is_none() {
            SendMessageW(h, EM_SETSEL, 0, -1);
        }
    }
}

/// The next control of the same row; buttons of a group are chosen right away.
fn neighbour(h: HWND, forward: bool) {
    unsafe {
        let radio = matches!(ctl(h).map(|c| &c.kind), Some(Kind::Radio));
        let mut list = Vec::new();
        let mut c = GetWindow(h, GW_HWNDFIRST);
        while !c.is_null() {
            let style = GetWindowLongW(c, GWL_STYLE) as u32;
            let group = matches!(ctl(c).map(|c| &c.kind), Some(Kind::Radio));
            if style & WS_VISIBLE != 0 && style & WS_DISABLED == 0 && if radio { group } else { group || style & WS_TABSTOP != 0 } {
                list.push(c);
            }
            c = GetWindow(c, GW_HWNDNEXT);
        }
        let Some(at) = list.iter().position(|&x| x == h) else { return };
        let next = list[(at + if forward { 1 } else { list.len() - 1 }) % list.len()];
        focus_by_key(next);
        if radio {
            choose(next);
        }
    }
}

// ---------- controls ----------

/// Draws the picture of a tile: into this square, in this colour.
pub type Picture = Box<dyn Fn(&Graphics, gdip::Rect, u32)>;

enum Kind {
    Push,
    Radio,
    Toggle,
    Tile(Picture),
    Icon(Picture),
    Chip { removable: bool, renamable: bool },
    Slider { min: i32, max: i32, step: i32 },
    Picker(Picker),
    Hint(String),
    Label { right: bool, middle: bool },
    Area,
    Panel,
    Combo { hovered: Cell<i32> },
}

struct Ctl {
    kind: Kind,
    original: WNDPROC,
    font: Cell<Font>,
    checked: Cell<bool>,                // also a selected chip and an open hint
    hover: Cell<bool>,
    pressed: Cell<bool>,
    value: Cell<i32>,
    color: Cell<i32>,                   // background of a button, text of a label, picture of a tile
    over: Cell<i32>,
    fill: RefCell<Vec<i32>>,
}

/// A control of a window. It lives as long as the window or until `destroy`.
#[derive(Clone, Copy, PartialEq)]
pub struct Control(pub HWND);

pub const NONE: Control = Control(null_mut());

/// Place in pixels: left, top, width, height.
pub type Place = (i32, i32, i32, i32);

/// Place in the units of the layout.
pub fn at(x: i32, y: i32, w: i32, h: i32) -> Place {
    (s(x), s(y), s(w), s(h))
}

fn ctl(h: HWND) -> Option<&'static Ctl> {
    unsafe {
        if h.is_null() || GetWindowLongPtrW(h, GWLP_WNDPROC) != ctl_proc as *const () as isize {
            return None;
        }
        (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Ctl).as_ref()
    }
}

fn is_combo(h: HWND) -> bool {
    matches!(ctl(h).map(|c| &c.kind), Some(Kind::Combo { .. }))
}

fn emit(h: HWND, ev: Ev) {
    unsafe { send(GetAncestor(h, GA_ROOT), h, GetDlgCtrlID(h), ev) };
}

fn create(parent: HWND, id: i32, class: PCWSTR, text: &str, style: u32, place: Place, font: Font, kind: Kind) -> Control {
    unsafe {
        let ex = if matches!(kind, Kind::Panel) { WS_EX_CONTROLPARENT } else { 0 };
        let h = CreateWindowExW(ex, class, wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style,
            place.0, place.1, place.2, place.3, parent, id as isize as HMENU, instance(), null());
        if h.is_null() {
            return NONE;
        }
        let data = Box::new(Ctl {
            kind,
            original: std::mem::transmute::<isize, WNDPROC>(GetWindowLongPtrW(h, GWLP_WNDPROC)),
            font: Cell::new(font),
            checked: Cell::new(false),
            hover: Cell::new(false),
            pressed: Cell::new(false),
            value: Cell::new(0),
            color: Cell::new(CARD),
            over: Cell::new(HOVER),
            fill: RefCell::new(Vec::new()),
        });
        SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(data) as isize);
        SetWindowLongPtrW(h, GWLP_WNDPROC, ctl_proc as *const () as isize);
        Control(h)
    }
}

/// A group of controls that is shown and hidden together.
pub fn panel(parent: HWND, place: Place) -> Control {
    create(parent, 0, w!("AsciiControl"), "", WS_CLIPCHILDREN, place, text_font(), Kind::Panel)
}

/// A rectangle that the handler draws.
pub fn area(parent: HWND, id: i32, place: Place) -> Control {
    create(parent, id, w!("AsciiControl"), "", 0, place, text_font(), Kind::Area)
}

/// A button; a text that is too long gets a smaller font. `margin` is the free width around the text.
pub fn button(parent: HWND, id: i32, place: Place, text: &str, margin: i32) -> Control {
    let font = text_font().fit(text, place.2 - margin);
    create(parent, id, w!("BUTTON"), text, WS_TABSTOP, place, font, Kind::Push)
}

/// Buttons side by side, one of which is always chosen. The ids follow one another.
pub fn radios(parent: HWND, first: i32, place: Place, texts: &[&str]) -> Vec<Control> {
    let row = panel(parent, place);
    texts.iter().enumerate().map(|(i, text)| {
        let p = row.slot(i, texts.len());
        let font = text_font().fit(text, p.2 - s(12));
        create(row.0, first + i as i32, w!("BUTTON"), text, BS_AUTORADIOBUTTON as u32, p, font, Kind::Radio)
    }).collect()
}

/// Where the text of a switch begins.
pub fn toggle_text() -> i32 {
    s(44)
}

pub fn toggle(parent: HWND, id: i32, place: Place, text: &str, font: Font) -> Control {
    let font = font.fit(text, place.2 - toggle_text());
    create(parent, id, w!("BUTTON"), text, WS_TABSTOP | BS_AUTOCHECKBOX as u32, place, font, Kind::Toggle)
}

/// A switch that looks like a tile with a picture and a name.
pub fn tile(parent: HWND, id: i32, place: Place, text: &str, picture: Picture) -> Control {
    let font = text_font().fit(text, place.2 - s(38));
    create(parent, id, w!("BUTTON"), text, WS_TABSTOP | BS_AUTOCHECKBOX as u32, place, font, Kind::Tile(picture))
}

/// A button with only a picture; the name is for screen readers.
pub fn icon(parent: HWND, id: i32, place: Place, name: &str, picture: Picture) -> Control {
    create(parent, id, w!("BUTTON"), name, WS_TABSTOP, place, text_font(), Kind::Icon(picture))
}

/// A button filled with a colour or a gradient. With `removable` it has a cross.
pub fn chip(parent: HWND, id: i32, place: Place, text: &str, colors: &[i32], removable: bool, renamable: bool) -> Control {
    let name = if text.is_empty() { color_name(colors) } else { text.to_string() };
    let c = create(parent, id, w!("BUTTON"), &name, WS_TABSTOP, place, chip_font(), Kind::Chip { removable, renamable });
    if let Some(d) = ctl(c.0) {
        *d.fill.borrow_mut() = colors.to_vec();
        d.value.set(!text.is_empty() as i32); // the text is shown, not only told to screen readers
    }
    c
}

fn color_name(colors: &[i32]) -> String {
    colors.iter().map(|c| format!("#{c:06X}")).collect::<Vec<_>>().join(", ")
}

pub fn slider(parent: HWND, id: i32, place: Place, name: &str, min: i32, max: i32, step: i32) -> Control {
    create(parent, id, w!("AsciiControl"), name, WS_TABSTOP, place, text_font(), Kind::Slider { min, max, step })
}

/// A question mark that explains a setting when the pointer or the Tab key gets to it.
pub fn hint(parent: HWND, x: i32, y: i32, text: &str) -> Control {
    create(parent, 0, w!("AsciiControl"), text, WS_TABSTOP, (x, y, s(17), s(17)), strong_font(), Kind::Hint(text.to_string()))
}

pub fn label(parent: HWND, place: Place, text: &str, font: Font, color: i32) -> Control {
    styled_label(parent, place, text, font, color, false, false)
}

pub fn styled_label(parent: HWND, place: Place, text: &str, font: Font, color: i32, right: bool, middle: bool) -> Control {
    let c = create(parent, 0, w!("STATIC"), text, 0x80, place, font, Kind::Label { right, middle });
    c.set_color(color);
    c
}

/// A label with a question mark right after its text.
pub fn explained(parent: HWND, place: Place, text: &str, font: Font, about: &str) -> Control {
    let width = (measure(text, font, 0, 0, true).0 + s(2)).min(place.2);
    let c = label(parent, (place.0, place.1, width, place.3), text, font, INK);
    hint(parent, place.0 + width + s(3), place.1, about);
    c
}

/// A field for text. Its height follows the font if `lines` is false. With ES_RIGHT it is for a right-to-left language.
pub fn edit(parent: HWND, id: i32, place: Place, text: &str, font: Font, style: i32, lines: bool) -> Control {
    unsafe {
        let height = if lines { place.3 } else { edit_height(font) };
        let extra = if lines { ES_MULTILINE | ES_AUTOVSCROLL } else { ES_AUTOHSCROLL };
        let ex = if style & ES_RIGHT != 0 { WS_EX_RIGHT | WS_EX_RTLREADING | WS_EX_LEFTSCROLLBAR } else { 0 };
        let h = CreateWindowExW(ex, w!("EDIT"), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | (style | extra) as u32,
            place.0, place.1, place.2, height, parent, id as isize as HMENU, instance(), null());
        SendMessageW(h, WM_SETFONT, font.native() as usize, 0);
        if !lines {
            SendMessageW(h, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, 0);
        }
        Control(h)
    }
}

pub fn edit_height(font: Font) -> i32 {
    font.line() + 7
}

/// A list that opens under its line.
pub fn combo(parent: HWND, id: i32, x: i32, y: i32, width: i32, lines: &[&str]) -> Control {
    let font = font("Segoe UI", 14.5);
    let height = font.line();
    let style = CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS;
    let c = create(parent, id, w!("COMBOBOX"), "", WS_TABSTOP | WS_VSCROLL | style as u32,
        (x, y, width, height * 14 + height + 12), font, Kind::Combo { hovered: Cell::new(-1) });
    unsafe {
        SendMessageW(c.0, WM_SETFONT, font.native() as usize, 0);
        SendMessageW(c.0, CB_SETITEMHEIGHT, 0, (height + 2) as isize);
        SendMessageW(c.0, CB_SETITEMHEIGHT, usize::MAX, (height + 2) as isize);
        for l in lines {
            SendMessageW(c.0, CB_ADDSTRING, 0, wide(l).as_ptr() as isize);
        }
        let shown = (lines.len() as i32).min(14);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(c.0, &mut r);
        SetWindowPos(c.0, null_mut(), 0, 0, width, r.bottom - r.top + height * shown + 2, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    c
}

pub fn picker(parent: HWND, id: i32, place: Place, name: &str, rgb: i32) -> Control {
    let p = Picker::default();
    p.take(rgb);
    create(parent, id, w!("AsciiControl"), name, WS_TABSTOP, place, text_font(), Kind::Picker(p))
}

impl Control {
    fn refresh(self) {
        unsafe { InvalidateRect(self.0, null(), 0) };
    }

    /// An area has to be drawn again.
    pub fn repaint(self) {
        self.refresh();
    }

    /// The most characters a field takes.
    pub fn limit(self, characters: usize) {
        unsafe { SendMessageW(self.0, EM_SETLIMITTEXT, characters, 0) };
    }

    /// Selects the whole text of a field.
    pub fn select_all(self) {
        unsafe { SendMessageW(self.0, EM_SETSEL, 0, -1) };
    }

    pub fn destroy(self) {
        unsafe { DestroyWindow(self.0) };
    }

    /// Destroys everything inside.
    pub fn clear(self) {
        unsafe {
            loop {
                let c = GetWindow(self.0, GW_CHILD);
                if c.is_null() {
                    break;
                }
                DestroyWindow(c);
            }
        }
    }

    pub fn size(self) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetClientRect(self.0, &mut r) };
        (r.right, r.bottom)
    }

    /// The place on the screen.
    pub fn bounds(self) -> RECT {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(self.0, &mut r) };
        r
    }

    /// One of the equal places side by side in this row.
    pub fn slot(self, index: usize, count: usize) -> Place {
        let (w, h) = self.size();
        let (i, n, gap) = (index as i32, count as i32, s(4));
        let x = i * (w + gap) / n;
        (x, 0, (i + 1) * (w + gap) / n - gap - x, h)
    }

    pub fn move_to(self, x: i32, y: i32) {
        unsafe { SetWindowPos(self.0, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    pub fn show(self, on: bool) {
        unsafe { ShowWindow(self.0, if on { SW_SHOWNA } else { SW_HIDE }) };
    }

    pub fn enable(self, on: bool) {
        unsafe { EnableWindow(self.0, on as BOOL) };
    }

    pub fn focus(self) {
        unsafe { SetFocus(self.0) };
    }

    pub fn text(self) -> String {
        unsafe {
            let mut b = vec![0u16; GetWindowTextLengthW(self.0) as usize + 1];
            GetWindowTextW(self.0, b.as_mut_ptr(), b.len() as i32);
            narrow(&b)
        }
    }

    pub fn set_text(self, text: &str) {
        if self.text() != text {
            unsafe { SetWindowTextW(self.0, wide(text).as_ptr()) };
            self.refresh();
        }
    }

    pub fn checked(self) -> bool {
        ctl(self.0).is_some_and(|c| c.checked.get())
    }

    /// Without an event. In a group the others are turned off.
    pub fn set_checked(self, on: bool) {
        let Some(c) = ctl(self.0) else { return };
        unsafe {
            if on && matches!(c.kind, Kind::Radio) {
                let mut other = GetWindow(self.0, GW_HWNDFIRST);
                while !other.is_null() {
                    if let Some(o) = ctl(other)
                        && other != self.0
                        && matches!(o.kind, Kind::Radio)
                    {
                        o.checked.replace(false);
                        tab_stop(other, false);
                        Control(other).refresh();
                    }
                    other = GetWindow(other, GW_HWNDNEXT);
                }
                tab_stop(self.0, true);
            }
        }
        if c.checked.replace(on) != on {
            self.refresh();
        }
    }

    pub fn value(self) -> i32 {
        ctl(self.0).map_or(0, |c| c.value.get())
    }

    /// Without an event.
    pub fn set_value(self, v: i32) {
        if let Some(c) = ctl(self.0)
            && let Kind::Slider { min, max, .. } = c.kind
        {
            c.value.set(v.clamp(min, max));
            self.refresh();
        }
    }

    pub fn set_color(self, rgb: i32) {
        if let Some(c) = ctl(self.0)
            && c.color.replace(rgb) != rgb
        {
            self.refresh();
        }
    }

    /// The main button of a window.
    pub fn accent(self, over: i32) {
        self.set_color(ACCENT);
        if let Some(c) = ctl(self.0) {
            c.over.set(over);
        }
    }

    pub fn set_font(self, font: Font) {
        if let Some(c) = ctl(self.0) {
            c.font.set(font);
            self.refresh();
        }
    }

    pub fn colors(self) -> Vec<i32> {
        ctl(self.0).map_or(Vec::new(), |c| c.fill.borrow().clone())
    }

    /// The only colour of a chip.
    pub fn set_fill(self, rgb: i32) {
        if let Some(c) = ctl(self.0)
            && *c.fill.borrow() != [rgb]
        {
            *c.fill.borrow_mut() = vec![rgb];
            unsafe { SetWindowTextW(self.0, wide(&color_name(&[rgb])).as_ptr()) };
            self.refresh();
        }
    }

    /// The colour of a palette.
    pub fn rgb(self) -> i32 {
        match ctl(self.0).map(|c| &c.kind) {
            Some(Kind::Picker(p)) => p.rgb(),
            _ => 0,
        }
    }

    pub fn set_rgb(self, rgb: i32) {
        if let Some(Kind::Picker(p)) = ctl(self.0).map(|c| &c.kind)
            && p.rgb() != rgb
        {
            p.take(rgb); // not when it is the same: that keeps the hue of grey and black points
            self.refresh();
        }
    }

    pub fn dropped(self) -> bool {
        unsafe { SendMessageW(self.0, CB_GETDROPPEDSTATE, 0, 0) != 0 }
    }

    /// The chosen line of a list, -1 if there is none.
    pub fn selected_line(self) -> i32 {
        unsafe { SendMessageW(self.0, CB_GETCURSEL, 0, 0) as i32 }
    }

    /// Without an event.
    pub fn select_line(self, line: i32) {
        if self.selected_line() != line {
            unsafe { SendMessageW(self.0, CB_SETCURSEL, line as usize, 0) };
            self.refresh();
        }
    }
}

unsafe fn tab_stop(h: HWND, on: bool) {
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    SetWindowLongW(h, GWL_STYLE, if on { style | WS_TABSTOP } else { style & !WS_TABSTOP } as i32);
}

/// A button of a group has been chosen by the user.
fn choose(h: HWND) {
    let c = Control(h);
    if !c.checked() {
        c.set_checked(true);
        emit(h, Ev::Check(true));
    }
}

/// Does what a click does.
fn click(h: HWND) {
    let Some(c) = ctl(h) else { return };
    if unsafe { IsWindowEnabled(h) } == 0 {
        return;
    }
    match c.kind {
        Kind::Push | Kind::Icon(_) | Kind::Chip { .. } => emit(h, Ev::Click),
        Kind::Radio => choose(h),
        Kind::Toggle | Kind::Tile(_) => {
            let on = !c.checked.get();
            Control(h).set_checked(on);
            emit(h, Ev::Check(on));
        }
        _ => {}
    }
}

fn cross(width: i32) -> RECT {
    let n = s(15);
    RECT { left: width - n - 1, top: 1, right: width - 1, bottom: n + 1 }
}

fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe extern "system" fn ctl_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Ctl;
    let Some(c) = p.as_ref() else { return DefWindowProcW(h, m, w, l) };
    let refresh = || {
        InvalidateRect(h, null(), 0);
    };
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    match m {
        WM_NCDESTROY => {
            hide_bubble(h);
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            let original = c.original;
            drop(Box::from_raw(p as *mut Ctl));
            return CallWindowProcW(original, h, m, w, l);
        }
        WM_DESTROY => return CallWindowProcW(c.original, h, m, w, l),
        WM_ERASEBKGND => {
            if matches!(c.kind, Kind::Panel) {
                fill_back(h, w as HDC);
            }
            return 1;
        }
        WM_PAINT => {
            paint(h, c);
            return 0;
        }
        _ => {}
    }
    if matches!(c.kind, Kind::Panel)
        && let Some(r) = parent_message(m, w, l)
    {
        return r;
    }
    if let Kind::Combo { .. } = c.kind {
        // the original draws some of its changes at once, so ours go over them
        let r = CallWindowProcW(c.original, h, m, w, l);
        if matches!(m, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_ENABLE | WM_KEYDOWN | WM_MOUSEMOVE | WM_MOUSELEAVE | CB_SETCURSEL) {
            refresh();
        }
        return r;
    }
    if matches!(c.kind, Kind::Panel | Kind::Label { .. } | Kind::Area) {
        if m == WM_NCHITTEST {
            return DefWindowProcW(h, m, w, l);
        }
        return DefWindowProcW(h, m, w, l);
    }
    match m {
        WM_SETCURSOR if (l & 0xFFFF) as u32 == HTCLIENT => {
            let id = match c.kind {
                Kind::Hint(_) => IDC_HELP,
                Kind::Picker(_) => IDC_CROSS,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), id));
            1
        }
        WM_ENABLE => {
            c.hover.set(false);
            c.pressed.set(false);
            refresh();
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            if matches!(c.kind, Kind::Hint(_)) {
                show_bubble(h, c, m == WM_SETFOCUS || c.hover.get());
            }
            refresh();
            if let Some(t) = top_data(GetAncestor(h, GA_ROOT)).filter(|t| !t.accept.get().is_null()) {
                InvalidateRect(t.accept.get(), null(), 0);
            }
            0
        }
        WM_SHOWWINDOW if w == 0 => {
            hide_bubble(h);
            0
        }
        WM_MOUSEMOVE => {
            if !c.hover.replace(true) {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                match c.kind {
                    Kind::Hint(_) => show_bubble(h, c, true),
                    Kind::Tile(_) | Kind::Icon(_) => emit(h, Ev::Enter),
                    _ => {}
                }
                refresh();
            }
            if w & 1 != 0 {
                match &c.kind {
                    Kind::Slider { .. } => slide(h, c, x),
                    Kind::Picker(p) => p.track(h, x, y),
                    _ => {}
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            c.hover.set(false);
            match c.kind {
                Kind::Hint(_) => show_bubble(h, c, GetFocus() == h),
                Kind::Tile(_) | Kind::Icon(_) => emit(h, Ev::Leave),
                _ => {}
            }
            refresh();
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if matches!(c.kind, Kind::Hint(_)) {
                return 0;
            }
            SetFocus(h);
            SetCapture(h);
            c.pressed.set(true);
            refresh();
            match &c.kind {
                Kind::Radio => choose(h), // at once, not on release
                Kind::Slider { .. } => slide(h, c, x),
                Kind::Picker(p) => {
                    p.grab(h, y);
                    p.track(h, x, y);
                }
                _ => {}
            }
            0
        }
        WM_LBUTTONUP => {
            let was = c.pressed.replace(false);
            ReleaseCapture();
            if let Kind::Picker(p) = &c.kind {
                p.drag.set(Drag::None);
            }
            refresh();
            let (width, height) = Control(h).size();
            if was && inside(RECT { left: 0, top: 0, right: width, bottom: height }, x, y) {
                match c.kind {
                    Kind::Chip { removable: true, .. } if inside(cross(width), x, y) => emit(h, Ev::Remove),
                    Kind::Radio => {}
                    _ => click(h),
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            c.pressed.set(false);
            refresh();
            0
        }
        WM_RBUTTONUP => {
            let (width, height) = Control(h).size();
            if matches!(c.kind, Kind::Chip { renamable: true, .. }) && inside(RECT { left: 0, top: 0, right: width, bottom: height }, x, y) {
                emit(h, Ev::Rename);
            }
            0
        }
        WM_KEYDOWN => {
            let k = w as u16;
            match &c.kind {
                Kind::Slider { step, .. } => {
                    if matches!(k, VK_LEFT | VK_DOWN) {
                        set_slider(h, c, c.value.get() - step);
                    }
                    if matches!(k, VK_RIGHT | VK_UP) {
                        set_slider(h, c, c.value.get() + step);
                    }
                }
                Kind::Picker(p) => p.key(h, k),
                Kind::Chip { removable: true, .. } if k == VK_DELETE => emit(h, Ev::Remove),
                Kind::Chip { renamable: true, .. } if k == VK_F2 => emit(h, Ev::Rename),
                Kind::Hint(_) => {}
                _ if k == VK_SPACE => {
                    c.hover.set(true);
                    c.pressed.set(true);
                    refresh();
                }
                _ => {}
            }
            0
        }
        WM_KEYUP => {
            if w as u16 == VK_SPACE && c.pressed.replace(false) {
                c.hover.set(false);
                refresh();
                click(h);
            }
            0
        }
        WM_SETTEXT => {
            refresh();
            DefWindowProcW(h, m, w, l)
        }
        WM_GETDLGCODE => match c.kind {
            Kind::Radio => (DLGC_RADIOBUTTON | DLGC_BUTTON) as LRESULT,
            Kind::Push => (DLGC_UNDEFPUSHBUTTON | DLGC_BUTTON) as LRESULT,
            Kind::Toggle | Kind::Tile(_) | Kind::Icon(_) | Kind::Chip { .. } => DLGC_BUTTON as LRESULT,
            _ => DLGC_WANTARROWS as LRESULT,
        },
        // what screen readers ask and do
        BM_CLICK => {
            click(h);
            0
        }
        BM_GETCHECK => c.checked.get() as LRESULT,
        WM_GETFONT => c.font.get().handle() as LRESULT,
        _ => DefWindowProcW(h, m, w, l),
    }
}

fn set_slider(h: HWND, c: &Ctl, v: i32) {
    let old = c.value.get();
    Control(h).set_value(v);
    if c.value.get() != old {
        emit(h, Ev::Value(c.value.get()));
    }
}

fn slide(h: HWND, c: &Ctl, x: i32) {
    let Kind::Slider { min, max, step } = c.kind else { return };
    let (width, height) = Control(h).size();
    let r = height / 3;
    let steps = (x - r) as f64 * (max - min) as f64 / (width - 2 * r) as f64 / step as f64;
    set_slider(h, c, min + step * round(steps));
}

// ---------- drawing ----------

/// Draws a control in memory first, so nothing flickers.
unsafe fn paint(h: HWND, c: &Ctl) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let (width, height) = Control(h).size();
    match c.kind {
        Kind::Panel => {}
        Kind::Area => {
            if let Some(top) = top_data(GetAncestor(h, GA_ROOT)) {
                match top.handler.try_borrow_mut() {
                    Ok(mut guard) => {
                        if let Some(handler) = guard.as_mut() {
                            handler.paint(GetDlgCtrlID(h), dc, width, height);
                        }
                    }
                    Err(_) => MISSED.with_borrow_mut(|m| m.push(h)),
                }
            }
        }
        _ => {
            if let Some(canvas) = Canvas::new(width, height) {
                draw(h, c, canvas.dc, width, height);
                GdiFlush();
                canvas.blit(dc, 0, 0, width, height, 0, 0);
            }
        }
    }
    EndPaint(h, &ps);
}

fn frame(dc: HDC, width: i32, height: i32, line: i32, rgb: i32) {
    let b = Brush::new(rgb);
    b.fill(dc, 0, 0, width, line);
    b.fill(dc, 0, height - line, width, height);
    b.fill(dc, 0, line, line, height - line);
    b.fill(dc, width - line, line, width, height - line);
}

/// Enter presses this button: it has the focus, or it is the main one and no other button has the focus.
unsafe fn is_default(h: HWND) -> bool {
    let focus = GetFocus();
    focus == h
        || top_data(GetAncestor(h, GA_ROOT)).is_some_and(|t| t.accept.get() == h || t.focus.get() == h)
            && !matches!(ctl(focus).map(|c| &c.kind), Some(Kind::Push | Kind::Icon(_) | Kind::Chip { .. }))
}

unsafe fn draw(h: HWND, c: &Ctl, dc: HDC, width: i32, height: i32) {
    let all = RECT { left: 0, top: 0, right: width, bottom: height };
    let enabled = IsWindowEnabled(h) != 0;
    let focused = GetFocus() == h;
    let (hover, checked) = (c.hover.get(), c.checked.get());
    let reading = if lang::right_to_left() { DT_RTLREADING } else { 0 };
    let back = |rgb| Brush::new(rgb).fill(dc, 0, 0, width, height);
    match &c.kind {
        Kind::Push | Kind::Radio => {
            back(match (c.pressed.get() && hover, checked, hover) {
                (true, ..) => ACCENT,
                (_, true, true) => ACCENT_HOVER,
                (_, true, false) => ACCENT,
                (_, false, true) => c.over.get(),
                _ => c.color.get(),
            });
            let color = if enabled { INK } else { LINE };
            draw_text(dc, &Control(h).text(), c.font.get(), all, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE | reading, true);
            frame(dc, width, height, if matches!(c.kind, Kind::Push) && is_default(h) { 2 } else { 1 }, LINE);
            if focused && CUES.get() {
                let b = Brush::new(FOCUS_LINE);
                let (l, t, r, e) = (4, 4, width - 4, height - 4);
                b.fill(dc, l, t, r, t + 1);
                b.fill(dc, l, e - 1, r, e);
                b.fill(dc, l, t, l + 1, e);
                b.fill(dc, r - 1, t, r, e);
            }
        }
        Kind::Toggle => {
            back(BACK);
            let (kh, kw) = (s(18), s(34));
            let y = (height - kh) / 2;
            let fill = if !checked { CARD } else if enabled { ACCENT } else { LINE };
            {
                let g = Graphics::new(dc);
                g.smooth();
                let shape = gdip::Path::capsule(1.0, y as f32, kw as f32, kh as f32);
                g.fill_path(&gdip::Brush::solid(gdip::opaque(fill)), &shape);
                let line = if focused { INK } else if checked { fill } else { DIM };
                g.path(&Pen::new(gdip::opaque(line), if focused { 2.0 } else { 1.0 }), &shape);
                let r = s(12);
                let x = if checked { kw - r - s(3) } else { s(4) };
                let knob = gdip::Brush::solid(gdip::opaque(if checked && enabled { INK } else { DIM }));
                g.fill_ellipse(&knob, rect(x as f32, y as f32 + (kh - r) as f32 / 2.0, r as f32, r as f32));
            }
            let r = RECT { left: toggle_text(), ..all };
            one_line(dc, &Control(h).text(), c.font.get(), r, if enabled { INK } else { DIM }, reading, false);
        }
        Kind::Tile(picture) => {
            back(if hover { HOVER } else if checked { CARD } else { BACK });
            let strong = focused && CUES.get();
            let line = if strong { INK } else if checked { ACCENT_HOVER } else { LINE };
            frame(dc, width, height, if checked || strong { 2 } else { 1 }, line);
            let (icon, left) = (s(18), s(9));
            {
                let g = Graphics::new(dc);
                let square = rect(left as f32, (height - icon) as f32 / 2.0, icon as f32, icon as f32);
                picture(&g, square, gdip::opaque(if checked { c.color.get() } else { LINE }));
            }
            let r = RECT { left: left + icon + s(7), right: width - 2, ..all };
            one_line(dc, &Control(h).text(), c.font.get(), r, if checked { INK } else { DIM }, DT_END_ELLIPSIS, false);
        }
        Kind::Icon(picture) => {
            back(if hover { HOVER } else if checked { CARD } else { BACK });
            let strong = focused && CUES.get();
            let line = if strong { INK } else if checked { ACCENT_HOVER } else { LINE };
            frame(dc, width, height, if checked || strong { 2 } else { 1 }, line);
            let side = s(20) as f32;
            let g = Graphics::new(dc);
            picture(&g, rect((width as f32 - side) / 2.0, (height as f32 - side) / 2.0, side, side), gdip::opaque(c.color.get()));
        }
        Kind::Chip { removable, .. } => draw_chip(h, c, dc, width, height, hover || focused || checked, *removable),
        Kind::Slider { min, max, .. } => {
            back(BACK);
            let g = Graphics::new(dc);
            g.smooth();
            let (r, y) = (height / 3, (height / 2) as f32);
            let x = (r + (c.value.get() - min) * (width - 2 * r) / (max - min)) as f32;
            let on = gdip::opaque(if enabled { SLIDER_ON } else { LINE });
            let thick = height as f32 / 7.0;
            g.lines(&Pen::new(gdip::opaque(LINE), thick), &[(r as f32, y), ((width - r) as f32, y)]);
            g.lines(&Pen::new(on, thick), &[(r as f32, y), (x, y)]);
            let knob = rect(x - r as f32 + 1.0, y - r as f32 + 1.0, (2 * r - 2) as f32, (2 * r - 2) as f32);
            g.fill_ellipse(&gdip::Brush::solid(gdip::opaque(if enabled { INK } else { DIM })), knob);
            if focused {
                g.ellipse(&Pen::new(on, 2.0), knob);
            }
        }
        Kind::Hint(_) => {
            back(BACK);
            let g = Graphics::new(dc);
            g.smooth();
            let circle = rect(0.5, 0.5, width as f32 - 2.0, height as f32 - 2.0);
            g.fill_ellipse(&gdip::Brush::solid(gdip::opaque(if checked { ACCENT } else { CARD })), circle);
            let ink = gdip::opaque(if checked { INK } else { DIM });
            g.ellipse(&Pen::new(ink, 1.0), circle);
            g.centred("?", "Segoe UI Semibold", 11.5 * scale(), &gdip::Brush::solid(ink), rect(0.5, 0.5, width as f32 - 1.0, height as f32 - 1.0));
        }
        Kind::Label { right, middle } => {
            back(BACK);
            let align = reading | if *right { DT_RIGHT } else { DT_LEFT };
            let (text, font, color) = (Control(h).text(), c.font.get(), c.color.get());
            if *middle {
                one_line(dc, &text, font, all, color, align, true);
            } else {
                draw_text(dc, &text, font, all, color, align | DT_WORDBREAK, true);
            }
        }
        Kind::Combo { .. } => {
            back(CARD);
            let line = SendMessageW(h, CB_GETCURSEL, 0, 0);
            if line >= 0 {
                let arrow = GetSystemMetrics(SM_CXVSCROLL) + 2;
                let r = RECT { left: 3, top: 3, right: width - arrow, bottom: height - 3 };
                one_line(dc, &line_text(h, line as usize), c.font.get(), r, INK, DT_END_ELLIPSIS, true);
            }
            frame(dc, width, height, 1, if focused { INK } else { LINE });
            let g = Graphics::new(dc);
            g.smooth();
            let (bw, a) = (GetSystemMetrics(SM_CXVSCROLL) + 2, s(4));
            let (x, y) = (width - bw / 2 - a / 2, height / 2);
            let points = [((x - a) as f32, (y - a / 2) as f32), (x as f32, (y + a / 2) as f32), ((x + a) as f32, (y - a / 2) as f32)];
            g.lines(&Pen::new(gdip::opaque(INK), 1.6 * scale()), &points);
        }
        Kind::Picker(p) => p.draw(dc, width, height, focused),
        Kind::Area | Kind::Panel => {}
    }
}

unsafe fn draw_chip(h: HWND, c: &Ctl, dc: HDC, width: i32, height: i32, strong: bool, removable: bool) {
    let shown = c.value.get() != 0;
    let light = if shown { 0.62 } else { 1.0 }; // darker under a white caption
    let colors: Vec<u32> = c.fill.borrow().iter().map(|&rgb| gdip::opaque(mix(0, rgb, light))).collect();
    {
        let g = Graphics::new(dc);
        let b = if colors.len() > 1 { gdip::Brush::gradient(0, 0, width, height, 0.0, &colors) } else { gdip::Brush::solid(colors.first().copied().unwrap_or(0xFF000000)) };
        g.fill_rect(&b, 0, 0, width, height);
        let all = rect(0.0, 0.0, width as f32 - 1.0, height as f32 - 1.0);
        if c.checked.get() {
            g.rectangle(&Pen::new(gdip::opaque(BACK), 7.0), all);
        }
        g.rectangle(&Pen::new(gdip::opaque(if strong { INK } else { LINE }), if strong { 3.0 } else { 1.0 }), all);
    }
    let cross = cross(width);
    if shown {
        let text = Control(h).text();
        let font = if removable { c.font.get() } else { c.font.get().fit(&text, width - s(4)) };
        let r = if removable { RECT { left: s(4), top: 0, right: cross.left - 1, bottom: height } } else { RECT { left: 0, top: 0, right: width, bottom: height } };
        let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        draw_text(dc, &text, font, RECT { left: r.left + 1, top: r.top + 1, right: r.right + 1, bottom: r.bottom + 1 }, 0, flags, false);
        draw_text(dc, &text, font, r, 0xFFFFFF, flags, false);
    }
    if removable {
        let g = Graphics::new(dc);
        g.smooth();
        let n = cross.right - cross.left;
        g.fill_rect(&gdip::Brush::solid(0xAA000000), cross.left, cross.top, n, n);
        let q = n / 3;
        let (l, t, r, b) = ((cross.left + q) as f32, (cross.top + q) as f32, (cross.right - q) as f32, (cross.bottom - q) as f32);
        let p = Pen::new(0xFFFFFFFF, 1.4 * scale());
        g.lines(&p, &[(l, t), (r, b)]);
        g.lines(&p, &[(r, t), (l, b)]);
    }
}

fn line_text(combo: HWND, line: usize) -> String {
    unsafe {
        let n = SendMessageW(combo, CB_GETLBTEXTLEN, line, 0).max(0) as usize;
        let mut b = vec![0u16; n + 1];
        SendMessageW(combo, CB_GETLBTEXT, line, b.as_mut_ptr() as isize);
        narrow(&b)
    }
}

/// A line of an open list.
unsafe fn list_line(d: &DRAWITEMSTRUCT) {
    let Some(c) = ctl(d.hwndItem) else { return };
    let Kind::Combo { hovered } = &c.kind else { return };
    if d.itemID == u32::MAX || d.itemState & ODS_COMBOBOXEDIT != 0 {
        return; // the closed line is drawn together with the whole control
    }
    let hot = d.itemState & ODS_SELECTED != 0;
    let r = d.rcItem;
    Brush::new(if hot { ACCENT } else { CARD }).fill(d.hDC, r.left, r.top, r.right, r.bottom);
    one_line(d.hDC, &line_text(d.hwndItem, d.itemID as usize), c.font.get(), r, INK, DT_END_ELLIPSIS, true);
    if hot && Control(d.hwndItem).dropped() && hovered.replace(d.itemID as i32) != d.itemID as i32 {
        emit(d.hwndItem, Ev::Hover(d.itemID as i32));
    }
}

// ---------- the bubble of a question mark ----------

fn bubble_flags() -> u32 {
    if lang::right_to_left() { DT_RTLREADING | DT_RIGHT } else { 0 }
}

/// The bubble stays inside the window and never covers the mark, otherwise it would flicker.
unsafe fn show_bubble(h: HWND, c: &Ctl, on: bool) {
    let Kind::Hint(text) = &c.kind else { return };
    if c.checked.replace(on) == on {
        return;
    }
    InvalidateRect(h, null(), 0);
    if !on {
        hide_bubble(h);
        return;
    }
    let old = BUBBLE.replace(null_mut());
    if !old.is_null() {
        let owner = GetWindowLongPtrW(old, GWLP_USERDATA) as HWND;
        DestroyWindow(old);
        if let Some(o) = ctl(owner) {
            o.checked.set(false);
            Control(owner).refresh();
        }
    }
    let size = measure(text, text_font(), s(290), bubble_flags(), true);
    let (w, e) = (size.0 + s(20), size.1 + s(16));
    let root = GetAncestor(h, GA_ROOT);
    let mark = Control(h).bounds();
    let (cw, ch) = Control(root).size();
    let mut at = POINT { x: mark.left, y: mark.top };
    ScreenToClient(root, &mut at);
    let (mw, mh) = (mark.right - mark.left, mark.bottom - mark.top);
    let x = (at.x + mw / 2 - w / 2).min(cw - w - s(8)).max(s(8)) - at.x;
    let y = if at.y > ch / 2 { -e - s(6) } else { mh + s(6) };
    let b = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST, w!("AsciiBubble"), wide(text).as_ptr(), WS_POPUP,
        mark.left + x, mark.top + y, w, e, root, null_mut(), instance(), null());
    SetWindowLongPtrW(b, GWLP_USERDATA, h as isize);
    BUBBLE.set(b);
    ShowWindow(b, SW_SHOWNOACTIVATE);
}

unsafe fn hide_bubble(h: HWND) {
    let b = BUBBLE.get();
    if !b.is_null() && GetWindowLongPtrW(b, GWLP_USERDATA) as HWND == h {
        BUBBLE.set(null_mut());
        DestroyWindow(b);
        if let Some(c) = ctl(h) {
            c.checked.set(false);
        }
    }
}

unsafe extern "system" fn bubble_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let (width, height) = Control(h).size();
            if let Some(canvas) = Canvas::new(width, height) {
                Brush::new(CARD).fill(canvas.dc, 0, 0, width, height);
                frame(canvas.dc, width, height, 1, ACCENT);
                let r = RECT { left: s(10), top: s(8), right: width - s(10), bottom: height - s(8) };
                draw_text(canvas.dc, &Control(h).text(), text_font(), r, INK, DT_WORDBREAK | bubble_flags(), true);
                GdiFlush();
                canvas.blit(dc, 0, 0, width, height, 0, 0);
            }
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => DefWindowProcW(h, m, w, l),
    }
}

// ---------- the palette field ----------

#[derive(Clone, Copy, PartialEq, Default)]
enum Drag {
    #[default]
    None,
    Field,
    Strip,
}

/// Saturation and brightness in a field, the hue in a strip below it.
/// Keyboard: arrows move the point in the field, PageUp and PageDown change the hue.
#[derive(Default)]
struct Picker {
    hue: Cell<f32>, // 0..360
    sat: Cell<f32>, // 0..1
    val: Cell<f32>,
    drag: Cell<Drag>,
}

fn hsv(h: f32, s: f32, v: f32) -> i32 {
    let mut c = 0;
    for i in 0..3 {
        let k = ((5 - 2 * i) as f32 + h / 60.0) % 6.0; // offsets 5, 3, 1 for red, green, blue
        let t = k.min(4.0 - k).clamp(0.0, 1.0);
        c = c << 8 | (255.0 * (v - v * s * t) + 0.5) as i32;
    }
    c
}

impl Picker {
    fn rgb(&self) -> i32 {
        hsv(self.hue.get(), self.sat.get(), self.val.get())
    }

    fn take(&self, rgb: i32) {
        let [r, g, b] = [16, 8, 0].map(|shift| (rgb >> shift & 255) as f32 / 255.0);
        let max = r.max(g.max(b));
        let d = max - r.min(g.min(b));
        self.val.set(max);
        self.sat.set(if max == 0.0 { 0.0 } else { d / max });
        if d == 0.0 {
            return; // grey has no hue of its own
        }
        let h = if max == r { (g - b) / d } else if max == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
        self.hue.set((h * 60.0 + 360.0) % 360.0);
    }

    fn set(&self, h: HWND, hue: f32, sat: f32, val: f32) {
        self.hue.set(hue.clamp(0.0, 359.9));
        self.sat.set(sat.clamp(0.0, 1.0));
        self.val.set(val.clamp(0.0, 1.0));
        Control(h).refresh();
        emit(h, Ev::Color(self.rgb()));
    }

    /// Height of the field, top of the strip.
    fn parts(height: i32) -> (i32, i32) {
        let strip = height / 9;
        (height - strip - strip / 2, height - strip)
    }

    fn grab(&self, h: HWND, y: i32) {
        let (field, strip) = Picker::parts(Control(h).size().1);
        self.drag.set(if y < (field + strip) / 2 { Drag::Field } else { Drag::Strip });
    }

    fn track(&self, h: HWND, x: i32, y: i32) {
        let (width, height) = Control(h).size();
        let (field, _) = Picker::parts(height);
        match self.drag.get() {
            Drag::Field => self.set(h, self.hue.get(), x as f32 / (width - 1) as f32, 1.0 - y as f32 / (field - 1) as f32),
            Drag::Strip => self.set(h, 360.0 * x as f32 / (width - 1) as f32, self.sat.get(), self.val.get()),
            Drag::None => {}
        }
    }

    fn key(&self, h: HWND, key: u16) {
        const STEP: f32 = 0.02;
        let (hue, sat, val) = (self.hue.get(), self.sat.get(), self.val.get());
        match key {
            VK_LEFT => self.set(h, hue, sat - STEP, val),
            VK_RIGHT => self.set(h, hue, sat + STEP, val),
            VK_UP => self.set(h, hue, sat, val + STEP),
            VK_DOWN => self.set(h, hue, sat, val - STEP),
            VK_PRIOR => self.set(h, hue + 5.0, sat, val),
            VK_NEXT => self.set(h, hue - 5.0, sat, val),
            _ => {}
        }
    }

    fn draw(&self, dc: HDC, width: i32, height: i32, focused: bool) {
        use gdip::{Brush as B, opaque};
        crate::win::Brush::new(BACK).fill(dc, 0, 0, width, height);
        let g = Graphics::new(dc);
        let (field, strip) = Picker::parts(height);
        let sh = height - strip;
        g.fill_rect(&B::gradient(0, 0, width, field, 0.0, &[0xFFFFFFFF, opaque(hsv(self.hue.get(), 1.0, 1.0))]), 0, 0, width, field);
        g.fill_rect(&B::gradient(0, 0, width, field, 90.0, &[0, 0xFF000000]), 0, 0, width, field);
        let rainbow: Vec<u32> = (0..7).map(|i| opaque(hsv(i as f32 * 60.0 % 360.0, 1.0, 1.0))).collect();
        g.fill_rect(&B::gradient(0, strip, width, sh, 0.0, &rainbow), 0, strip, width, sh);

        g.smooth();
        let r = 6.max(height / 26) as f32;
        let (w, f) = (width as f32, field as f32);
        let x = (self.sat.get() * (w - 1.0)).min(w - r - 1.0).max(r);
        let y = ((1.0 - self.val.get()) * (f - 1.0)).min(f - r - 1.0).max(r);
        let hx = (self.hue.get() / 360.0 * (w - 1.0)).min(w - r / 2.0 - 1.0).max(r / 2.0);
        let point = rect(x - r, y - r, 2.0 * r, 2.0 * r);
        let mark = rect(hx - r / 2.0, strip as f32 + 1.0, r, sh as f32 - 3.0);
        g.fill_ellipse(&B::solid(opaque(self.rgb())), point);
        let (dark, light) = (Pen::new(0xFF000000, if focused { 5.0 } else { 4.0 }), Pen::new(0xFFFFFFFF, 2.0));
        g.ellipse(&dark, point);
        g.ellipse(&light, point);
        g.rectangle(&dark, mark);
        g.rectangle(&light, mark);
    }
}

// ---------- other ----------

/// Calls `Handler::timer` every so many milliseconds; 0 stops it.
pub fn timer(top: HWND, id: usize, ms: u32) {
    unsafe {
        if ms == 0 {
            KillTimer(top, id);
        } else {
            SetTimer(top, id, ms, None);
        }
    }
}

/// Changes many controls without showing the steps in between.
pub fn at_once(top: HWND, work: impl FnOnce()) {
    unsafe {
        SendMessageW(top, WM_SETREDRAW, 0, 0);
        work();
        SendMessageW(top, WM_SETREDRAW, 1, 0);
        RedrawWindow(top, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
}

/// A window that cannot be minimized: a question.
pub fn no_minimize(top: HWND) {
    unsafe { SetWindowLongW(top, GWL_STYLE, (GetWindowLongW(top, GWL_STYLE) as u32 & !WS_MINIMIZEBOX) as i32) };
}

pub fn warning(owner: HWND, title: &str, text: &str) {
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONWARNING) };
}
