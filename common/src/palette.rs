//! The window where a colour is mixed: field, hex code, the colour before and after.

use crate::ini;
use crate::lang::t;
use crate::ui::{self, Control, Ev, Handler, at, s};
use crate::win::*;
use windows_sys::Win32::UI::WindowsAndMessaging::ES_UPPERCASE;

const PICKER: i32 = 1;
const HEX: i32 = 2;
const SAMPLE: i32 = 3;
const OK: i32 = 4;
const CANCEL: i32 = 5;

struct Palette {
    top: HWND,
    owner: HWND,
    id: i32,
    before: i32,
    picker: Control,
    hex: Control,
    sample: Control,
    written: String, // what the program itself has put into the field
}

/// Opens the palette over a window. The owner gets `Ev::Color` with this id on every change, so the picture
/// shows the colour at once, and `Ev::Done` at the end.
pub fn open(owner: HWND, id: i32, current: i32) {
    let title = t("palette").trim_end_matches(['…', '.']);
    let top = ui::window(title, s(340), s(376), owner);
    let picker = ui::picker(top, PICKER, at(20, 20, 300, 250), title, current);
    let sample = ui::area(top, SAMPLE, at(20, 284, 150, 28));
    ui::styled_label(top, at(180, 284, 24, 26), "#", ui::text_font(), ui::DIM, true, true);
    let code = format!("{current:06X}");
    let hex = ui::edit(top, HEX, at(208, 284, 112, 28), &code, ui::font("Consolas", 16.0), ES_UPPERCASE, false);
    hex.limit(7); // room for a pasted "#"
    let ok = ui::button(top, OK, at(175, 326, 145, 34), "OK", 0);
    ok.accent(ui::ACCENT_HOVER);
    let cancel = ui::button(top, CANCEL, at(20, 326, 145, 34), t("cancel"), 0);
    ui::keys(top, ok, cancel);
    ui::show(top, Box::new(Palette { top, owner, id, before: current, picker, hex, sample, written: code }), picker.0);
}

impl Palette {
    fn live(&self, rgb: i32) {
        self.sample.repaint();
        ui::send(self.owner, null_mut(), self.id, Ev::Color(rgb));
    }

    fn done(&self, ok: bool) {
        ui::send(self.owner, null_mut(), self.id, Ev::Done(ok, if ok { self.picker.rgb() } else { self.before }));
        ui::close(self.top);
    }
}

impl Handler for Palette {
    fn event(&mut self, id: i32, ev: Ev) {
        match (id, ev) {
            (PICKER, Ev::Color(rgb)) => {
                self.written = format!("{rgb:06X}");
                self.hex.set_text(&self.written);
                self.live(rgb);
            }
            (HEX, Ev::Text) => {
                let text = self.hex.text();
                let code = text.trim().trim_start_matches('#');
                if text != self.written
                    && code.len() == 6
                    && let Some(rgb) = ini::color(code)
                {
                    self.written = text;
                    self.picker.set_rgb(rgb);
                    self.live(rgb);
                }
            }
            (OK, Ev::Click) => self.done(true),
            (CANCEL, Ev::Click) => self.done(false),
            _ => {}
        }
    }

    fn paint(&mut self, _id: i32, dc: HDC, width: i32, height: i32) {
        let half = width / 2;
        Brush::new(self.before).fill(dc, 0, 0, half, height);
        Brush::new(self.picker.rgb()).fill(dc, half, 0, width, height);
    }
}
