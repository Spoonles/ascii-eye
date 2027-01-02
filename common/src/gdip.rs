//! Smooth shapes with GDI+. The library is loaded only when something is really drawn with it.

use crate::win::*;
use std::cell::Cell;
use std::ffi::c_void;

type Ptr = *mut c_void;
type Status = i32;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

mod api {
    use super::*;
    crate::dynamic!("gdiplus.dll", "system", {
        fn GdiplusStartup(token: *mut usize, input: *const [usize; 3], output: Ptr) -> Status = 1;
        fn GdiplusShutdown(token: usize) -> () = ();
        fn GdipCreateFromHDC(dc: HDC, g: *mut Ptr) -> Status = 1;
        fn GdipGetImageGraphicsContext(image: Ptr, g: *mut Ptr) -> Status = 1;
        fn GdipDeleteGraphics(g: Ptr) -> Status = 1;
        fn GdipSetSmoothingMode(g: Ptr, mode: i32) -> Status = 1;
        fn GdipTranslateWorldTransform(g: Ptr, x: f32, y: f32, order: i32) -> Status = 1;
        fn GdipScaleWorldTransform(g: Ptr, x: f32, y: f32, order: i32) -> Status = 1;
        fn GdipResetWorldTransform(g: Ptr) -> Status = 1;
        fn GdipCreateSolidFill(color: u32, brush: *mut Ptr) -> Status = 1;
        fn GdipCreateLineBrushFromRectWithAngleI(r: *const [i32; 4], a: u32, b: u32, angle: f32, scalable: BOOL, wrap: i32, brush: *mut Ptr) -> Status = 1;
        fn GdipSetLinePresetBlend(brush: Ptr, colors: *const u32, at: *const f32, n: i32) -> Status = 1;
        fn GdipDeleteBrush(brush: Ptr) -> Status = 1;
        fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut Ptr) -> Status = 1;
        fn GdipDeletePen(pen: Ptr) -> Status = 1;
        fn GdipFillRectangleI(g: Ptr, brush: Ptr, x: i32, y: i32, w: i32, h: i32) -> Status = 1;
        fn GdipFillEllipse(g: Ptr, brush: Ptr, x: f32, y: f32, w: f32, h: f32) -> Status = 1;
        fn GdipDrawEllipse(g: Ptr, pen: Ptr, x: f32, y: f32, w: f32, h: f32) -> Status = 1;
        fn GdipDrawRectangle(g: Ptr, pen: Ptr, x: f32, y: f32, w: f32, h: f32) -> Status = 1;
        fn GdipDrawLines(g: Ptr, pen: Ptr, points: *const Point, n: i32) -> Status = 1;
        fn GdipCreatePath(fill: i32, path: *mut Ptr) -> Status = 1;
        fn GdipDeletePath(path: Ptr) -> Status = 1;
        fn GdipStartPathFigure(path: Ptr) -> Status = 1;
        fn GdipClosePathFigure(path: Ptr) -> Status = 1;
        fn GdipAddPathLine(path: Ptr, x1: f32, y1: f32, x2: f32, y2: f32) -> Status = 1;
        fn GdipAddPathBezier(path: Ptr, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, x4: f32, y4: f32) -> Status = 1;
        fn GdipAddPathArc(path: Ptr, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> Status = 1;
        fn GdipGetPathWorldBounds(path: Ptr, bounds: *mut Rect, matrix: Ptr, pen: Ptr) -> Status = 1;
        fn GdipFillPath(g: Ptr, brush: Ptr, path: Ptr) -> Status = 1;
        fn GdipDrawPath(g: Ptr, pen: Ptr, path: Ptr) -> Status = 1;
        fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, bits: *mut u8, image: *mut Ptr) -> Status = 1;
        fn GdipDisposeImage(image: Ptr) -> Status = 1;
        fn GdipCreateFontFamilyFromName(name: PCWSTR, collection: Ptr, family: *mut Ptr) -> Status = 1;
        fn GdipDeleteFontFamily(family: Ptr) -> Status = 1;
        fn GdipCreateFont(family: Ptr, size: f32, style: i32, unit: i32, font: *mut Ptr) -> Status = 1;
        fn GdipDeleteFont(font: Ptr) -> Status = 1;
        fn GdipCreateStringFormat(flags: i32, language: u16, format: *mut Ptr) -> Status = 1;
        fn GdipDeleteStringFormat(format: Ptr) -> Status = 1;
        fn GdipSetStringFormatAlign(format: Ptr, align: i32) -> Status = 1;
        fn GdipSetStringFormatLineAlign(format: Ptr, align: i32) -> Status = 1;
        fn GdipDrawString(g: Ptr, text: PCWSTR, n: i32, font: Ptr, r: *const Rect, format: Ptr, brush: Ptr) -> Status = 1;
    });
}
use api::*;

const PIXEL: i32 = 2;

thread_local!(static SESSIONS: Cell<(u32, usize)> = const { Cell::new((0, 0)) });

/// GDI+ works while at least one of these exists.
pub struct Session(());

impl Session {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Session {
        let (n, mut token) = SESSIONS.get();
        if n == 0 {
            unsafe { GdiplusStartup(&mut token, &[1, 0, 0], null_mut()) };
        }
        SESSIONS.set((n + 1, token));
        Session(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let (n, token) = SESSIONS.get();
        SESSIONS.set((n - 1, token));
        if n == 1 {
            unsafe { GdiplusShutdown(token) };
        }
    }
}

/// 0xRRGGBB without transparency.
pub fn opaque(rgb: i32) -> u32 {
    0xFF00_0000 | rgb as u32
}

pub struct Graphics(Ptr);

impl Graphics {
    pub fn new(dc: HDC) -> Graphics {
        let mut g = null_mut();
        unsafe { GdipCreateFromHDC(dc, &mut g) };
        Graphics(g)
    }

    pub fn smooth(&self) {
        unsafe { GdipSetSmoothingMode(self.0, 4) };
    }

    pub fn sharp(&self) {
        unsafe { GdipSetSmoothingMode(self.0, 3) };
    }

    pub fn translate(&self, x: f32, y: f32) {
        unsafe { GdipTranslateWorldTransform(self.0, x, y, 0) };
    }

    pub fn scale(&self, k: f32) {
        unsafe { GdipScaleWorldTransform(self.0, k, k, 0) };
    }

    pub fn reset(&self) {
        unsafe { GdipResetWorldTransform(self.0) };
    }

    pub fn fill_rect(&self, b: &Brush, x: i32, y: i32, w: i32, h: i32) {
        unsafe { GdipFillRectangleI(self.0, b.0, x, y, w, h) };
    }

    pub fn fill_ellipse(&self, b: &Brush, r: Rect) {
        unsafe { GdipFillEllipse(self.0, b.0, r.x, r.y, r.w, r.h) };
    }

    pub fn ellipse(&self, p: &Pen, r: Rect) {
        unsafe { GdipDrawEllipse(self.0, p.0, r.x, r.y, r.w, r.h) };
    }

    pub fn rectangle(&self, p: &Pen, r: Rect) {
        unsafe { GdipDrawRectangle(self.0, p.0, r.x, r.y, r.w, r.h) };
    }

    pub fn lines(&self, p: &Pen, points: &[(f32, f32)]) {
        let v: Vec<Point> = points.iter().map(|&(x, y)| Point { x, y }).collect();
        unsafe { GdipDrawLines(self.0, p.0, v.as_ptr(), v.len() as i32) };
    }

    pub fn fill_path(&self, b: &Brush, p: &Path) {
        unsafe { GdipFillPath(self.0, b.0, p.0) };
    }

    pub fn path(&self, pen: &Pen, p: &Path) {
        unsafe { GdipDrawPath(self.0, pen.0, p.0) };
    }

    /// Text in the middle of a rectangle.
    pub fn centred(&self, text: &str, family: &str, size: f32, b: &Brush, r: Rect) {
        unsafe {
            let (mut f, mut font, mut format) = (null_mut(), null_mut(), null_mut());
            GdipCreateFontFamilyFromName(wide(family).as_ptr(), null_mut(), &mut f);
            if f.is_null() {
                return;
            }
            GdipCreateFont(f, size, 0, PIXEL, &mut font);
            GdipCreateStringFormat(0, 0, &mut format);
            GdipSetStringFormatAlign(format, 1);
            GdipSetStringFormatLineAlign(format, 1);
            GdipDrawString(self.0, wide(text).as_ptr(), -1, font, &r, format, b.0);
            GdipDeleteStringFormat(format);
            GdipDeleteFont(font);
            GdipDeleteFontFamily(f);
        }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

pub struct Brush(Ptr);

impl Brush {
    /// 0xAARRGGBB
    pub fn solid(argb: u32) -> Brush {
        let mut b = null_mut();
        unsafe { GdipCreateSolidFill(argb, &mut b) };
        Brush(b)
    }

    /// Colours at equal distances over a rectangle: from left to right, or from top to bottom with the angle 90.
    pub fn gradient(x: i32, y: i32, w: i32, h: i32, angle: f32, colors: &[u32]) -> Brush {
        let mut b = null_mut();
        unsafe {
            // a little larger than the area, otherwise the gradient wraps on the edge
            GdipCreateLineBrushFromRectWithAngleI(&[x - 1, y - 1, w + 2, h + 2], colors[0], colors[colors.len() - 1], angle, 0, 0, &mut b);
            if colors.len() > 2 {
                let at: Vec<f32> = (0..colors.len()).map(|i| i as f32 / (colors.len() - 1) as f32).collect();
                GdipSetLinePresetBlend(b, colors.as_ptr(), at.as_ptr(), at.len() as i32);
            }
        }
        Brush(b)
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        unsafe { GdipDeleteBrush(self.0) };
    }
}

pub struct Pen(Ptr);

impl Pen {
    pub fn new(argb: u32, width: f32) -> Pen {
        let mut p = null_mut();
        unsafe { GdipCreatePen1(argb, width, 0, &mut p) };
        Pen(p)
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe { GdipDeletePen(self.0) };
    }
}

pub struct Path(Ptr);

impl Path {
    /// A rectangle with round ends: a switch.
    pub fn capsule(x: f32, y: f32, right: f32, h: f32) -> Path {
        let mut p = null_mut();
        unsafe {
            GdipCreatePath(0, &mut p);
            GdipAddPathArc(p, x, y, h, h, 90.0, 180.0);
            GdipAddPathArc(p, right - h, y, h, h, 270.0, 180.0);
            GdipClosePathFigure(p);
        }
        Path(p)
    }

    /// Absolute M, L, C and Z commands.
    pub fn outline(d: &str) -> Path {
        let mut p = null_mut();
        unsafe { GdipCreatePath(0, &mut p) };
        let mut at = (0.0, 0.0);
        let mut rest = d;
        while let Some(c) = rest.chars().next() {
            let end = rest[1..].find(['M', 'L', 'C', 'Z']).map_or(rest.len(), |i| i + 1);
            let v: Vec<f32> = rest[1..end].split(' ').filter_map(|n| n.parse().ok()).collect();
            rest = &rest[end..];
            let to = if let [.., x, y] = v[..] { (x, y) } else { at };
            unsafe {
                match (c, &v[..]) {
                    ('Z', _) => {
                        GdipClosePathFigure(p);
                    }
                    ('M', _) => {
                        GdipStartPathFigure(p);
                    }
                    ('L', _) => {
                        GdipAddPathLine(p, at.0, at.1, to.0, to.1);
                    }
                    (_, &[x1, y1, x2, y2, ..]) => {
                        GdipAddPathBezier(p, at.0, at.1, x1, y1, x2, y2, to.0, to.1);
                    }
                    _ => {}
                }
            }
            at = to;
        }
        Path(p)
    }

    pub fn bounds(&self) -> Rect {
        let mut r = Rect::default();
        unsafe { GdipGetPathWorldBounds(self.0, &mut r, null_mut(), null_mut()) };
        r
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        unsafe { GdipDeletePath(self.0) };
    }
}

/// Draws into a black picture in memory and gives its points, line by line.
pub fn picture(width: usize, height: usize, draw: impl FnOnce(&Graphics)) -> Vec<u32> {
    let _session = Session::new();
    let mut bits = vec![0u32; width * height];
    unsafe {
        let (mut image, mut g) = (null_mut(), null_mut());
        // 32 bits without transparency, over our own memory
        GdipCreateBitmapFromScan0(width as i32, height as i32, width as i32 * 4, 0x0002_2009, bits.as_mut_ptr().cast(), &mut image);
        GdipGetImageGraphicsContext(image, &mut g);
        draw(&Graphics(g));
        GdipDisposeImage(image);
    }
    bits
}
