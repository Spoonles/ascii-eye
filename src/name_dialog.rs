//! Asks for the name of a gradient. The name may stay empty.

use crate::settings::MAX_NAME;
use common::lang::{self, t};
use common::ui::{self, Control, Ev, Handler, at};
use common::win::*;
use windows_sys::Win32::UI::WindowsAndMessaging::ES_RIGHT;

const NAME: i32 = 1;
const OK: i32 = 2;
const CANCEL: i32 = 3;

struct NameDialog {
    top: HWND,
    owner: HWND,
    id: i32,
    name: Control,
}

/// The owner gets `Ev::Name` with this id at the end, without a name if the user has changed their mind.
pub fn open(owner: HWND, id: i32, current: &str, colors: &[i32]) {
    let (_, _, width, height) = at(0, 0, 340, 150);
    let top = ui::window(t("gradient.name"), width, height, owner);
    ui::chip(top, 0, at(20, 18, 300, 24), "", colors, false, false).enable(false);
    let style = if lang::right_to_left() { ES_RIGHT } else { 0 };
    let name = ui::edit(top, NAME, at(20, 54, 300, 28), current, ui::font("Segoe UI", 15.0), style, false);
    name.limit(MAX_NAME);
    let ok = ui::button(top, OK, at(175, 98, 145, 34), "OK", 0);
    ok.accent(ui::HOVER);
    let cancel = ui::button(top, CANCEL, at(20, 98, 145, 34), t("cancel"), 0);
    ui::keys(top, ok, cancel);
    ui::show(top, Box::new(NameDialog { top, owner, id, name }), name.0);
    name.select_all();
}

impl Handler for NameDialog {
    fn event(&mut self, id: i32, ev: Ev) {
        if let (OK | CANCEL, Ev::Click) = (id, ev) {
            ui::send(self.owner, null_mut(), self.id, Ev::Name((id == OK).then(|| self.name.text())));
            ui::close(self.top);
        }
    }
}
