//! Pictures of the characters the wallpapers are made of.

use crate::win::*;

/// Brightness of every point of every character, one character after another.
pub struct Atlas {
    pub cell_w: usize,
    pub cell_h: usize,
    pub data: Vec<u8>,
}

/// Draws the characters once; afterwards they are only copied.
/// `font` is the height for CreateFont; `top` gets the free height left by the font and says where a line begins.
pub fn build(glyphs: &str, cell_h: i32, font: i32, top: impl Fn(i32) -> i32) -> Option<Atlas> {
    unsafe {
        let probe = CreateCompatibleDC(null_mut());
        let font = CreateFontW(font, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 4, 0x31, w!("Consolas"));
        let old = SelectObject(probe, font);
        let mut extent = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(probe, w!("M"), 1, &mut extent);
        let cell_w = extent.cx.max(1);
        let atlas = Canvas::new(cell_w, cell_h).map(|mut canvas| {
            let old = SelectObject(canvas.dc, font);
            SetBkColor(canvas.dc, 0);
            SetTextColor(canvas.dc, 0xFFFFFF);
            let r = RECT { left: 0, top: 0, right: cell_w, bottom: cell_h };
            let mut data = Vec::with_capacity(glyphs.len() * (cell_w * cell_h) as usize);
            for g in glyphs.encode_utf16() {
                ExtTextOutW(canvas.dc, 0, top(cell_h - extent.cy), ETO_OPAQUE, &r, &g, 1, null());
                GdiFlush();
                data.extend(canvas.pixels().iter().map(|&p| p as u8));
            }
            SelectObject(canvas.dc, old);
            Atlas { cell_w: cell_w as usize, cell_h: cell_h as usize, data }
        });
        SelectObject(probe, old);
        DeleteObject(font);
        DeleteDC(probe);
        atlas
    }
}
