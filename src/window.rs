//! Settings window. It runs in its own process that ends with the window, so the wallpaper itself stays light.

use crate::clipboard;
use crate::eye::{Eye, Look};
use crate::name_dialog;
use crate::settings::{self, FLOWS, KINDS, MAX_COLORS, MAX_SAVED, PARTS, SIZE, Saved, Settings, Style};
use crate::style_code;
use common::app::{self, App, Picture, Place, Tick};
use common::lang::{self, t};
use common::palette;
use common::ui::{self, Control, Ev, Handler, at, s};
use common::win::*;
use std::io;
use std::time::Instant;
use windows_sys::Win32::UI::WindowsAndMessaging::ES_READONLY;

const W: i32 = 460;
const H: i32 = 746;
const EDGE: i32 = 24;
const INNER: i32 = W - 2 * EDGE;
const PREVIEW_HEIGHT: i32 = 204;
const HINT_X: i32 = W - EDGE - 17;

const SOLID_COLORS: [i32; 10] = [0xE53935, 0xFF8A1F, 0xFFD93B, 0x34C759, 0x1FD1C1, 0x2F80FF, 0x9646FF, 0xFF3EAC, 0xFFFFFF, 0x8E93A3];
#[rustfmt::skip]
const BACKGROUNDS: [i32; 10] = [
    settings::DARK_BACKGROUND, 0x000000, 0x0B1533, 0x1B0E33, 0x0C2A2A, 0x10261A, 0x331014, 0x33240E, 0x2B2B33, 0x5A5568,
];
const READY: [(&str, &[i32]); 6] = [
    ("rainbow", &[0x00E5FF, 0x3A6EFF, 0x9646FF, 0xFF3EAC, 0xFFA43C, 0x5AFFAA]),
    ("neon", &[0xFF2BD6, 0x7A2BFF, 0x00F0FF]),
    ("ocean", &[0x0A4DFF, 0x00B3FF, 0x00FFD0]),
    ("fire", &[0xFF2A00, 0xFF8A00, 0xFFE14D]),
    ("forest", &[0x1E9E4A, 0x8EE34D, 0xF2E66B]),
    ("ice", &[0xFFFFFF, 0x9FD8FF, 0x5B8CFF]),
];

// controls
const PREVIEW: i32 = 1;
const LOOKS: i32 = 2;
const LANGUAGE: i32 = 3;
const STARTUP: i32 = 4;
const RESET: i32 = 5;
const SOLID: i32 = 6;
const ADD_MY_COLOR: i32 = 7;
const ADD_COLOR: i32 = 8;
const ADD_MY_GRADIENT: i32 = 9;
const SPEED: i32 = 10;
const LIVELY: i32 = 11;
const BLINK: i32 = 12;
const SLEEP: i32 = 13;
const PUPIL: i32 = 14;
const AROUND: i32 = 15;
const CLICK: i32 = 16;
const OFTEN: i32 = 17;
const SIZE_BAR: i32 = 18;
const SHIFT_X: i32 = 19;
const SHIFT_Y: i32 = 20;
const BACKGROUND: i32 = 21;
const CODE: i32 = 22;
const COPY: i32 = 23;
const PASTE: i32 = 24;
const UNDO: i32 = 25;
const TABS: i32 = 30;
const PART_TABS: i32 = 40;
const KIND_TABS: i32 = 50;
const FLOW_TABS: i32 = 60;
const SOLID_CHIPS: i32 = 100;
const MY_COLORS: i32 = 200;
const COLORS: i32 = 300;
const READY_CHIPS: i32 = 400;
const MY_GRADIENTS: i32 = 500;
const BACK_CHIPS: i32 = 600;
// not controls: what the small windows send
const PICKED: i32 = 700;
const NAMED: i32 = 701;

const FRAMES: usize = 1;
const SAVER: usize = 2;
const COPY_MARK: usize = 3;
const PASTE_MARK: usize = 4;
const CHECK_MARK: &str = "\u{2713}";

/// What the open palette changes.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Solid,
    /// The same, and the colour is added to the saved ones.
    MyColor,
    Color(usize),
    /// The last colour of the gradient, which goes away on Cancel.
    NewColor,
    Background,
}

/// Controls that are created again when the language changes.
struct Controls {
    page_tabs: Vec<Control>,
    pages: [Control; 4], // colours, liveliness, place and background, style code
    looks: Control,
    part_tabs: Vec<Control>,
    kind_tabs: Vec<Control>,
    flow_tabs: Vec<Control>,
    solid_page: Control,
    solid_chips: Vec<Control>,
    solid: Control,
    my_color_row: Control,
    my_colors: Vec<Control>,
    gradient_page: Control,
    one_note: Control,
    color_row: Control,
    colors: Vec<Control>,
    my_gradient_row: Control,
    speed_label: Control,
    speed: Control,
    lively: Control,
    blink: Control,
    sleep: Control,
    pupil: Control,
    around: Control,
    click: Control,
    often_label: Control,
    often: Control,
    size_label: Control,
    size: Control,
    shift_x: Control,
    shift_y: Control,
    back_chips: Vec<Control>,
    background: Control,
    code: Control,
    copy: Control,
    paste: Control,
    undo: Control,
    code_error: Control,
    languages: Control,
    footer: Control,
}

struct Window {
    app: &'static App,
    top: HWND,
    preview: Control,
    base: Control,
    c: Controls,
    set: Settings,
    look: Look,
    eye: Option<Eye>,
    clock: Instant,
    page: usize,
    /// The part of the eye being edited.
    part: usize,
    target: Target,
    /// The saved gradient that gets a new name; None adds another one.
    renamed: Option<usize>,
    /// Style code to go back to after pasting another one.
    before: Option<String>,
    /// Time of the last frame and of the last saving.
    last: f64,
    saved: f64,
    saving: bool,
    mouse_down: bool,
}

pub fn open(app: &'static App) {
    let set = Settings::load();
    // on a small screen with a large scale the window still has to fit
    let work = ui::work_area(true);
    ui::set_scale(ui::screen_scale().min((work.bottom - work.top) as f32 / (H as f32 + 45.0)));
    ui::init();
    lang::use_language(&set.language);

    let top = ui::window(app.title, s(W), s(H), null_mut());
    let preview = ui::area(top, PREVIEW, at(0, 0, W, PREVIEW_HEIGHT));
    let base = ui::panel(top, at(0, PREVIEW_HEIGHT, W, H - PREVIEW_HEIGHT));
    let mut w = Window {
        app,
        top,
        preview,
        base,
        c: build(app, base.0, &set),
        look: Look::new(&set),
        eye: None,
        clock: Instant::now(),
        page: 0,
        part: 0,
        target: Target::Solid,
        renamed: None,
        before: None,
        last: 0.0,
        saved: 0.0,
        saving: false,
        mouse_down: false,
        set,
    };
    w.create_eye();
    w.show_page(0);
    w.sync();
    let first = w.c.page_tabs[0];
    ui::timer(top, FRAMES, 33);
    ui::show(top, Box::new(w), first.0);
    ui::run(top);
}

// ---------- building the window ----------

fn title(parent: Control, y: i32, width: i32, key: &'static str) -> Control {
    ui::label(parent.0, at(EDGE, y, width, 22), t(key), ui::strong_font(), ui::INK)
}

/// A title beside a control: a long text gets a smaller font.
fn short_title(parent: Control, y: i32, width: i32, key: &'static str) -> Control {
    ui::label(parent.0, at(EDGE, y, width, 22), t(key), ui::strong_font().fit(t(key), s(width) - s(6)), ui::INK)
}

fn explained_title(parent: Control, y: i32, key: &'static str, about: &'static str) {
    ui::explained(parent.0, at(EDGE, y, INNER, 22), t(key), ui::strong_font(), t(about));
}

fn note(parent: HWND, y: i32, height: i32, text: &str) -> Control {
    ui::label(parent, at(EDGE, y, INNER, height), text, ui::text_font(), ui::DIM)
}

/// Equal chips in a row, a colour each.
fn chips(parent: Control, y: i32, first: i32, colors: &[i32]) -> Vec<Control> {
    let row = ui::panel(parent.0, at(EDGE, y, INNER, 36));
    colors.iter().enumerate().map(|(i, &rgb)| ui::chip(row.0, first + i as i32, row.slot(i, colors.len()), "", &[rgb], false, false)).collect()
}

/// The chosen colour and the button that opens the palette.
fn palette_row(parent: Control, y: i32, id: i32) -> Control {
    let chip = ui::chip(parent.0, id, at(EDGE, y, 60, 36), "", &[0], false, false);
    ui::button(parent.0, id, at(EDGE + 68, y, INNER - 68, 36), t("palette"), 0);
    chip
}

/// A switch with its explanation.
fn switch(parent: Control, id: i32, indent: i32, y: i32, key: &'static str, about: &'static str) -> Control {
    let font = if id == LIVELY { ui::strong_font() } else { ui::text_font() };
    let toggle = ui::toggle(parent.0, id, at(EDGE + indent, y, INNER - indent - 28, 28), t(key), font);
    ui::hint(parent.0, s(HINT_X), s(y + 5), t(about));
    toggle
}

/// Everything except the preview.
fn build(app: &App, base: HWND, set: &Settings) -> Controls {
    let below = |y: i32| y - PREVIEW_HEIGHT;
    let page_tabs = ui::radios(base, TABS, at(EDGE, below(252), INNER, 32), &[t("colors"), t("lively"), t("view"), t("code")]);
    let pages: [Control; 4] = std::array::from_fn(|_| ui::panel(base, at(0, below(294), W, 376)));
    let bar = |p: Control, id, key, (min, max): (i32, i32), step, x, y| ui::slider(p.0, id, at(x, y, W - EDGE - x, 28), t(key), min, max, step);

    // colours
    let p = pages[0];
    let part_tabs = ui::radios(p.0, PART_TABS, at(EDGE, 0, INNER, 34), &[t("iris"), t("white"), t("lids"), t("lashes")]);
    let kind_tabs = ui::radios(p.0, KIND_TABS, at(EDGE, 42, INNER, 32), &[t("solid"), t("gradient")]);

    let solid_page = ui::panel(p.0, at(0, 86, W, 290));
    title(solid_page, 0, INNER, "color");
    let solid_chips = chips(solid_page, 24, SOLID_CHIPS, &SOLID_COLORS);
    let solid = palette_row(solid_page, 78, SOLID);
    explained_title(solid_page, 134, "mycolors", "tip.saved");
    let my_color_row = ui::panel(solid_page.0, at(EDGE, 158, INNER, 36));

    let gradient_page = ui::panel(p.0, at(0, 86, W, 290));
    let g = gradient_page.0;
    let flow_tabs = ui::radios(g, FLOW_TABS, at(EDGE, 0, INNER - 25, 32), &[t("together"), t("turn"), t("still")]);
    let about = [("together", "tip.together"), ("turn", "tip.turn"), ("still", "tip.still")].map(|(k, tip)| format!("{} – {}", t(k), t(tip)));
    ui::hint(g, s(HINT_X), s(8), &about.join("\n"));
    title(gradient_page, 40, 110, "colors");
    let one = t("one");
    let one_note = ui::label(g, at(EDGE + 112, 42, INNER - 112, 22), one, ui::text_font().fit(one, s(INNER - 112) - s(6)), ui::DIM);
    let color_row = ui::panel(g, at(EDGE, 62, INNER, 34));
    title(gradient_page, 104, INNER, "ready");
    let row = ui::panel(g, at(EDGE, 126, INNER, 28));
    for (i, (key, colors)) in READY.iter().enumerate() {
        let place = row.slot(i, READY.len());
        ui::chip(row.0, READY_CHIPS + i as i32, place, t(key), colors, false, false).set_font(ui::chip_font().fit(t(key), place.2 - s(4)));
    }
    explained_title(gradient_page, 162, "mygradients", "tip.gradients");
    let my_gradient_row = ui::panel(g, at(EDGE, 184, INNER, 60));
    let text = t("speed");
    let speed_label = ui::explained(g, at(EDGE, 258, 150, 22), text, ui::strong_font().fit(text, s(150) - s(6)), t("tip.speed"));
    let speed = bar(gradient_page, SPEED, "speed", (1, 10), 1, 200, 254);

    // liveliness
    let p = pages[1];
    let lively = switch(p, LIVELY, 0, 0, "lively", "tip.lively");
    let blink = switch(p, BLINK, 24, 42, "blink", "tip.blink");
    let text = t("often");
    let place = (s(EDGE + 24) + ui::toggle_text(), s(84), s(130), s(22));
    let often_label = ui::label(p.0, place, text, ui::text_font().fit(text, s(130) - s(6)), ui::INK);
    let often = bar(p, OFTEN, "often", (1, 10), 1, 230, 80);
    let sleep = switch(p, SLEEP, 24, 118, "sleep", "tip.sleep");
    let pupil = switch(p, PUPIL, 24, 156, "pupil", "tip.pupil");
    let around = switch(p, AROUND, 24, 194, "around", "tip.around");
    let click = switch(p, CLICK, 24, 232, "click", "tip.click");

    // place and background
    let p = pages[2];
    let size_label = title(p, 4, 170, "size");
    let size = bar(p, SIZE_BAR, "size", SIZE, 5, 200, 0);
    short_title(p, 46, 170, "horizontal");
    short_title(p, 88, 170, "vertical");
    let shift_x = bar(p, SHIFT_X, "horizontal", (-100, 100), 5, 200, 42);
    let shift_y = bar(p, SHIFT_Y, "vertical", (-100, 100), 5, 200, 84);
    title(p, 136, INNER, "background");
    let back_chips = chips(p, 160, BACK_CHIPS, &BACKGROUNDS);
    let background = palette_row(p, 206, BACKGROUND);

    // style code
    let p = pages[3];
    explained_title(p, 0, "code", "tip.code");
    let code = ui::edit(p.0, CODE, at(EDGE, 28, INNER, 118), "", ui::font("Consolas", 14.0), ES_READONLY, true);
    let row = ui::panel(p.0, at(EDGE, 156, INNER, 38));
    let [copy, paste, undo] = std::array::from_fn(|i| ui::button(row.0, COPY + i as i32, row.slot(i, 3), t(["copy", "paste", "undo"][i]), s(14)));
    let code_error = note(p.0, 204, 60, "");

    // above and below the pages
    short_title(Control(base), below(218), 100, "eye");
    let looks = ui::combo(base, LOOKS, s(130), s(below(213)), s(W - EDGE - 130), &[t("classic"), t("realistic"), t("galaxy")]);
    let all = lang::all();
    let names: Vec<&str> = all.iter().map(|l| l.1).collect();
    let languages = ui::combo(base, LANGUAGE, s(EDGE), s(below(679)), s(128), &names);
    languages.select_line(all.iter().position(|l| l.0 == set.language).map_or(-1, |i| i as i32));
    ui::button(base, STARTUP, at(156, below(676), 132, 32), t("startup"), s(18));
    ui::button(base, RESET, at(316, below(676), 98, 32), t("reset"), s(18));
    ui::hint(base, s(291), s(below(684)), t("tip.startup"));
    ui::hint(base, s(HINT_X), s(below(684)), t("tip.reset"));
    let footer = note(base, below(720), 22, &format!("{} {}  ·  open source, MIT", app.title, app.version));

    Controls {
        page_tabs, pages, looks, part_tabs, kind_tabs, flow_tabs, solid_page, solid_chips, solid, my_color_row, my_colors: Vec::new(),
        gradient_page, one_note, color_row, colors: Vec::new(), my_gradient_row, speed_label, speed,
        lively, blink, sleep, pupil, around, click, often_label, often, size_label, size, shift_x, shift_y, back_chips, background,
        code, copy, paste, undo, code_error, languages, footer,
    }
}

impl Window {
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn style(&mut self) -> &mut Style {
        &mut self.set.parts_mut()[self.part]
    }

    // ---------- preview ----------

    fn create_eye(&mut self) {
        let area = self.preview.bounds();
        let cell = if self.set.kind == settings::Kind::Classic { s(6).max(5) } else { s(3).max(3) };
        let mut eye = Eye::create(Place { window: self.preview.0, area, work: area }, &self.look, cell);
        if let (Some(new), Some(old)) = (&mut eye, &self.eye) {
            new.go_on(old);
        }
        self.eye = eye;
    }

    /// Gives the preview the new settings.
    fn apply(&mut self) {
        let look = Look::new(&self.set);
        let same = Eye::same(&self.look, &look);
        self.look = look;
        if !same {
            self.create_eye();
        } else if let Some(eye) = &mut self.eye {
            eye.invalidate(&self.look);
        }
    }

    fn animate(&mut self) {
        let now = self.now();
        let step = (now - self.last).min(0.1) as f32;
        self.last = now;
        let Some(eye) = self.eye.as_mut().filter(|_| unsafe { IsIconic(self.top) } == 0) else { return };
        // while looks are being tried the eye faces the user
        let cursor = app::cursor().filter(|_| !self.c.looks.dropped());
        let click = self.look.clicks && app::mouse_pressed(&mut self.mouse_down);
        eye.frame(&self.look, &Tick { now, step, cursor, click });
    }

    // ---------- state ----------

    /// Shows the new settings in the preview and saves them a moment later.
    fn changed(&mut self) {
        self.describe();
        self.apply();
        if !self.saving {
            // a click is saved at once, dragging must not write the file for every pixel
            self.saving = true;
            ui::timer(self.top, SAVER, if self.now() - self.saved > 0.2 { 1 } else { 60 });
        }
    }

    fn flush(&mut self) {
        ui::timer(self.top, SAVER, 0);
        self.saving = false;
        self.saved = self.now();
        match self.set.save() {
            Ok(()) => self.app.notify_wallpaper(),
            Err(e) => self.c.footer.set_text(&format!("{}: {e}", t("savefail"))),
        }
    }

    /// Fills all controls from the settings of the selected part.
    fn sync(&mut self) {
        let (c, set) = (&self.c, &self.set);
        let style = &set.parts()[self.part];
        c.looks.select_line(set.kind as i32);
        c.part_tabs[self.part].set_checked(true);
        c.kind_tabs[style.gradient as usize].set_checked(true);
        c.flow_tabs[style.flow as usize].set_checked(true);
        c.speed.set_value(style.speed);
        c.lively.set_checked(set.lively);
        c.blink.set_checked(set.blinks);
        c.sleep.set_checked(set.sleeps);
        c.pupil.set_checked(set.pupil);
        c.around.set_checked(set.around);
        c.click.set_checked(set.clicks);
        c.often.set_value(set.blink_rate);
        c.size.set_value(set.size);
        c.shift_x.set_value(set.shift_x);
        c.shift_y.set_value(set.shift_y);
        self.fill_rows();
        self.describe();
    }

    fn describe(&mut self) {
        let (c, set) = (&self.c, &self.set);
        let style = &set.parts()[self.part];
        let color = |on| if on { ui::INK } else { ui::DIM };
        c.solid_page.show(!style.gradient);
        c.gradient_page.show(style.gradient);
        c.one_note.show(style.colors.len() == 1);
        c.speed.enable(style.animated());
        c.speed_label.set_color(color(style.animated()));
        c.solid.set_fill(style.solid);
        c.background.set_fill(set.background);
        c.solid_chips.iter().chain(&c.my_colors).for_each(|chip| chip.set_checked(chip.colors() == [style.solid]));
        c.back_chips.iter().for_each(|chip| chip.set_checked(chip.colors() == [set.background]));
        // the palette changes them live
        c.colors.iter().zip(&style.colors).for_each(|(chip, &rgb)| chip.set_fill(rgb));
        [c.blink, c.sleep, c.pupil, c.around, c.click].iter().for_each(|toggle| toggle.enable(set.lively));
        c.often.enable(set.lively && set.blinks);
        c.often_label.set_color(color(set.lively && set.blinks));
        c.size_label.set_text(&format!("{}  {}%", t("size"), set.size));
        c.code.set_text(&style_code::make(set));
        c.undo.show(self.before.is_some());
    }

    fn fill_rows(&mut self) {
        let (c, set) = (&mut self.c, &self.set);
        let colors = &set.parts()[self.part].colors;
        let add = |row: Control, id, place| {
            let b = ui::button(row.0, id, place, "+", 0);
            b.set_font(ui::font("Segoe UI", 17.0));
            b
        };
        let fill = |row: Control, first: i32, list: &[i32], removable: bool| -> Vec<Control> {
            row.clear();
            list.iter().enumerate().map(|(i, &rgb)| ui::chip(row.0, first + i as i32, row.slot(i, 8), "", &[rgb], removable, false)).collect()
        };
        c.my_colors = fill(c.my_color_row, MY_COLORS, &set.my_colors, true);
        if set.my_colors.len() < MAX_SAVED {
            add(c.my_color_row, ADD_MY_COLOR, c.my_color_row.slot(set.my_colors.len(), 8));
        }
        c.colors = fill(c.color_row, COLORS, colors, colors.len() > 1);
        if colors.len() < MAX_COLORS {
            add(c.color_row, ADD_COLOR, c.color_row.slot(colors.len(), 8));
        }

        // saved gradients stand in two lines of four: there has to be room for the names
        let row = c.my_gradient_row;
        let gap = s(4);
        let height = (row.size().1 - gap) / 2;
        let slot = |i: usize| {
            let (x, _, width, _) = row.slot(i % 4, 4);
            (x, i as i32 / 4 * (height + gap), width, height)
        };
        row.clear();
        for (i, saved) in set.my_gradients.iter().enumerate() {
            ui::chip(row.0, MY_GRADIENTS + i as i32, slot(i), saved.name(), &saved.colors, true, true);
        }
        if set.my_gradients.len() < MAX_SAVED {
            add(row, ADD_MY_GRADIENT, slot(set.my_gradients.len())).enable(colors.len() > 1);
        }
    }

    /// After a change in the lists of colours.
    fn refill(&mut self) {
        self.changed();
        self.fill_rows();
        self.describe();
    }

    fn use_gradient(&mut self, colors: Vec<i32>) {
        self.style().colors = colors;
        self.refill();
    }

    fn show_page(&mut self, page: usize) {
        self.page = page;
        self.c.page_tabs[page].set_checked(true);
        self.c.pages.iter().enumerate().for_each(|(i, p)| p.show(i == page));
    }

    /// The colour the palette changes.
    fn edited(&mut self) -> Option<&mut i32> {
        match self.target {
            Target::Background => Some(&mut self.set.background),
            Target::Solid | Target::MyColor => Some(&mut self.style().solid),
            Target::Color(i) => self.style().colors.get_mut(i),
            Target::NewColor => self.style().colors.last_mut(),
        }
    }

    /// Opens the palette; the eye follows it live and gets the old colour back on Cancel.
    fn pick(&mut self, target: Target) {
        self.target = target;
        if let Some(&mut rgb) = self.edited() {
            palette::open(self.top, PICKED, rgb);
        }
    }

    fn edit(&mut self, rgb: i32) {
        if let Some(c) = self.edited() {
            *c = rgb;
        }
        self.changed();
    }

    fn picked(&mut self, ok: bool, rgb: i32) {
        self.edit(rgb);
        match self.target {
            Target::MyColor if ok => {
                if !self.set.my_colors.contains(&rgb) {
                    self.set.my_colors.push(rgb);
                }
                self.refill();
            }
            Target::NewColor => {
                if !ok {
                    self.style().colors.pop();
                }
                self.refill();
            }
            _ => {}
        }
    }

    fn named(&mut self, name: &str) {
        match self.renamed {
            Some(i) => {
                if let Some(saved) = self.set.my_gradients.get_mut(i) {
                    saved.rename(name);
                }
            }
            None => {
                let colors = self.style().colors.clone();
                self.set.my_gradients.push(Saved::new(name, colors));
            }
        }
        self.refill();
    }

    fn set_solid(&mut self, rgb: i32) {
        self.style().solid = rgb;
        self.changed();
    }

    /// Shows a look in the preview only.
    fn show_look(&mut self, line: i32) {
        if let Some(&kind) = KINDS.get(line as usize)
            && self.set.kind != kind
        {
            self.set.kind = kind;
            self.apply();
        }
    }

    fn choose_look(&mut self) {
        let line = self.c.looks.selected_line();
        if !self.c.looks.dropped() && line >= 0 {
            self.show_look(line);
            self.sync();
            self.changed();
        }
    }

    fn reset(&mut self) {
        match self.page {
            1 => self.set.reset_life(),
            2 => self.set.reset_view(),
            _ => self.set.reset_look(),
        }
        self.sync();
        self.changed();
    }

    fn change_language(&mut self) {
        let Some(l) = lang::all().get(self.c.languages.selected_line() as usize).copied() else { return };
        self.set.language = l.0.to_string();
        lang::use_language(l.0);
        ui::at_once(self.top, || {
            self.base.clear();
            self.c = build(self.app, self.base.0, &self.set);
            self.show_page(self.page);
            self.sync();
        });
        self.changed();
        self.c.languages.focus();
    }

    // ---------- style code ----------

    /// Shows a check mark on the button for a moment if the clipboard has worked, or the error.
    fn mark(&mut self, result: io::Result<()>, button: Control, timer: usize) {
        match result {
            Ok(()) => {
                self.c.code_error.set_text("");
                button.set_text(CHECK_MARK);
                ui::timer(self.top, timer, 1200);
            }
            Err(e) => self.c.code_error.set_text(&e.to_string()),
        }
    }

    fn paste(&mut self) {
        let text = match clipboard::paste(self.top) {
            Ok(text) => text,
            Err(e) => return self.c.code_error.set_text(&e.to_string()),
        };
        let old = style_code::make(&self.set);
        if !style_code::apply(&mut self.set, &text) {
            return self.c.code_error.set_text(t("badcode"));
        }
        self.before = Some(old);
        self.sync();
        self.changed();
        self.mark(Ok(()), self.c.paste, PASTE_MARK);
    }

    fn undo(&mut self) {
        if let Some(code) = self.before.take() {
            style_code::apply(&mut self.set, &code);
            self.sync();
            self.changed();
        }
    }
}

impl Handler for Window {
    fn event(&mut self, id: i32, ev: Ev) {
        let index = |first: i32| (id - first) as usize;
        match (id, ev) {
            (LOOKS, Ev::Open) => {
                // a look that is only being tried must not be saved
                if self.saving {
                    self.flush();
                }
            }
            (LOOKS, Ev::Hover(line)) => {
                if self.c.looks.dropped() {
                    self.show_look(line);
                }
            }
            (LOOKS, Ev::Close | Ev::Select) => self.choose_look(),
            (LANGUAGE, Ev::Select) => self.change_language(),
            (STARTUP, Ev::Click) => app::open_startup_apps(),
            (RESET, Ev::Click) => self.reset(),
            (SOLID, Ev::Click) => self.pick(Target::Solid),
            (BACKGROUND, Ev::Click) => self.pick(Target::Background),
            (ADD_MY_COLOR, Ev::Click) => self.pick(Target::MyColor),
            (ADD_COLOR, Ev::Click) => {
                let colors = &mut self.style().colors;
                if let Some(&last) = colors.last() {
                    colors.push(last);
                    self.pick(Target::NewColor);
                }
            }
            (ADD_MY_GRADIENT, Ev::Click) => {
                self.renamed = None;
                name_dialog::open(self.top, NAMED, "", &self.set.parts()[self.part].colors);
            }
            (PICKED, Ev::Color(rgb)) => self.edit(rgb),
            (PICKED, Ev::Done(ok, rgb)) => self.picked(ok, rgb),
            (NAMED, Ev::Name(Some(name))) => self.named(&name),
            (LIVELY | BLINK | SLEEP | PUPIL | AROUND | CLICK, Ev::Check(on)) => {
                let set = &mut self.set;
                *match id {
                    LIVELY => &mut set.lively,
                    BLINK => &mut set.blinks,
                    SLEEP => &mut set.sleeps,
                    PUPIL => &mut set.pupil,
                    AROUND => &mut set.around,
                    _ => &mut set.clicks,
                } = on;
                self.changed();
            }
            (SPEED | OFTEN | SIZE_BAR | SHIFT_X | SHIFT_Y, Ev::Value(v)) => {
                *match id {
                    SPEED => &mut self.style().speed,
                    OFTEN => &mut self.set.blink_rate,
                    SIZE_BAR => &mut self.set.size,
                    SHIFT_X => &mut self.set.shift_x,
                    _ => &mut self.set.shift_y,
                } = v;
                self.changed();
            }
            (CODE, Ev::Focus) => self.c.code.select_all(),
            (COPY, Ev::Click) => {
                let result = clipboard::copy(self.top, &style_code::make(&self.set));
                self.mark(result, self.c.copy, COPY_MARK);
            }
            (PASTE, Ev::Click) => self.paste(),
            (UNDO, Ev::Click) => self.undo(),
            (TABS..PART_TABS, Ev::Check(_)) => self.show_page(index(TABS)),
            (PART_TABS..KIND_TABS, Ev::Check(_)) => {
                self.part = index(PART_TABS).min(PARTS - 1);
                self.sync();
            }
            (KIND_TABS..FLOW_TABS, Ev::Check(_)) => {
                self.style().gradient = index(KIND_TABS) == 1;
                self.changed();
            }
            (FLOW_TABS..SOLID_CHIPS, Ev::Check(_)) => {
                self.style().flow = FLOWS[index(FLOW_TABS)];
                self.changed();
            }
            (SOLID_CHIPS..MY_COLORS, Ev::Click) => self.set_solid(SOLID_COLORS[index(SOLID_CHIPS)]),
            (MY_COLORS..COLORS, ev @ (Ev::Click | Ev::Remove)) => {
                let i = index(MY_COLORS);
                if let Some(&rgb) = self.set.my_colors.get(i) {
                    if ev == Ev::Click {
                        self.set_solid(rgb);
                    } else {
                        self.set.my_colors.remove(i);
                        self.refill();
                    }
                }
            }
            (COLORS..READY_CHIPS, Ev::Click) => self.pick(Target::Color(index(COLORS))),
            (COLORS..READY_CHIPS, Ev::Remove) => {
                let colors = &mut self.style().colors;
                if colors.len() > 1 && index(COLORS) < colors.len() {
                    colors.remove(index(COLORS));
                    self.refill();
                }
            }
            (READY_CHIPS..MY_GRADIENTS, Ev::Click) => self.use_gradient(READY[index(READY_CHIPS)].1.to_vec()),
            (MY_GRADIENTS..BACK_CHIPS, ev) => {
                let i = index(MY_GRADIENTS);
                let Some(saved) = self.set.my_gradients.get(i) else { return };
                match ev {
                    Ev::Click => self.use_gradient(saved.colors.clone()),
                    Ev::Rename => {
                        self.renamed = Some(i);
                        name_dialog::open(self.top, NAMED, saved.name(), &saved.colors);
                    }
                    Ev::Remove => {
                        self.set.my_gradients.remove(i);
                        self.refill();
                    }
                    _ => {}
                }
            }
            (BACK_CHIPS..PICKED, Ev::Click) => {
                self.set.background = BACKGROUNDS[index(BACK_CHIPS)];
                self.changed();
            }
            _ => {}
        }
    }

    fn timer(&mut self, id: usize) {
        match id {
            FRAMES => self.animate(),
            SAVER => self.flush(),
            COPY_MARK | PASTE_MARK => {
                ui::timer(self.top, id, 0);
                let (button, key) = if id == COPY_MARK { (self.c.copy, "copy") } else { (self.c.paste, "paste") };
                button.set_text(t(key));
            }
            _ => {}
        }
    }

    fn moved(&mut self) {
        if let Some(eye) = &mut self.eye {
            eye.move_to(self.preview.bounds());
        }
    }

    fn paint(&mut self, _id: i32, dc: HDC, width: i32, height: i32) {
        match &self.eye {
            Some(eye) if !eye.stale() => eye.paint_all(dc),
            _ => Brush::new(ui::BACK).fill(dc, 0, 0, width, height),
        }
    }

    fn closing(&mut self) {
        if self.saving {
            self.flush();
        }
    }
}
