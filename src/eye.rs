//! The eye on one monitor. The picture is a grid of characters; each frame repaints
//! only the cells whose character or colour has changed.

use crate::art::{self, Art};
use crate::settings::{DARK_BACKGROUND, Flow, IRIS, Kind, LASHES, LIDS, PARTS, Settings, WHITE};
use common::app::{Picture, Place, Tick};
use common::glyphs;
use common::ini::Ini;
use common::math::{self, atan, cosf, expf, powf, round, sinf, smooth};
use common::random::Random;
use common::win::*;
use std::rc::Rc;
use windows_sys::Win32::System::SystemInformation::GetTickCount;

const GLYPHS: &str = " .`:-~=+*coa#%8@/\\|_"; // from empty to dense, then lines for the lashes
const SLASH: i32 = 16;
const BACKSLASH: i32 = 17;
const BAR: i32 = 18;

const HUES: i32 = 192;
const LEVELS: i32 = 64;
/// Levels above the full one go to white.
const FULL_LEVEL: i32 = 48;
/// The mode after the parts of the eye.
const GLINT: usize = PARTS;
/// How often the gradient of a resting eye moves.
const HUE_INTERVAL: f64 = 1.0 / 16.0;
/// The eyeball is always drawn on it.
const DARK: u32 = DARK_BACKGROUND as u32;
/// An empty cell of the eyeball; 0 is an empty cell of the background.
const HOLLOW: i32 = (GLINT as i32) << 19;
/// Seconds without the mouse.
const SLEEP_AFTER: f64 = 60.0;

// grid limits of the classic look, in units of half the eye width
const HALF_W: f32 = 1.22;
const HALF_H: f32 = 0.74;
// the opening is symmetric about the screen centre
const UP: f32 = 0.41;
const LOW: f32 = 0.41;
const BALL: f32 = 1.12;
const IRIS_R: f32 = 0.41;
const TAU: f32 = 6.2831853;

// reactions to a click: the eye squints, trembles or gets scared and looks away
const SQUINT: i32 = 0;
const TREMBLE: i32 = 1;
const SCARE: i32 = 2;
const REACTIONS: i32 = 3;
const REACTION_TIME: f64 = 0.8;

/// Settings in the form the eyes need; shared by all monitors.
pub struct Look {
    kind: Kind,
    palette: Vec<u32>,
    animated: [bool; PARTS],
    coloured: [bool; PARTS],
    spread: [f32; PARTS],
    period: [f64; PARTS],
    /// Part of the hue loop from the first colour to the last.
    turn: [f32; PARTS],
    blinks: bool,
    sleeps: bool,
    pupil_moves: bool,
    glances: bool,
    pub clicks: bool,
    /// Longer or shorter pauses between blinks.
    blink_pace: f64,
    size: i32,
    shift_x: i32,
    shift_y: i32,
    background: i32,
}

impl Look {
    pub fn new(s: &Settings) -> Look {
        let parts = s.parts();
        let spread: [f32; PARTS] = std::array::from_fn(|i| if parts[i].flow == Flow::InTurn { 0.0 } else { HUES as f32 });
        Look {
            kind: s.kind,
            palette: palette(s),
            animated: std::array::from_fn(|i| parts[i].animated()),
            coloured: std::array::from_fn(|i| parts[i].coloured()),
            spread,
            period: std::array::from_fn(|i| parts[i].period()),
            turn: std::array::from_fn(|i| {
                let n = parts[i].colors.len() as f32;
                spread[i] * (n - 1.0) / n
            }),
            blinks: s.lively && s.blinks,
            sleeps: s.lively && s.sleeps,
            pupil_moves: s.lively && s.pupil,
            glances: s.lively && s.around,
            clicks: s.lively && s.clicks,
            blink_pace: unsafe { math::pow(3.0, (5 - s.blink_rate) as f64 / 4.0) },
            size: s.size,
            shift_x: s.shift_x,
            shift_y: s.shift_y,
            background: s.background,
        }
    }
}

/// The colours of each part form a closed loop with smooth transitions.
fn palette(s: &Settings) -> Vec<u32> {
    let mut p = vec![0; (PARTS + 1) << 14];
    for m in 0..=PARTS {
        let style = s.parts().get(m);
        let from = if m == LIDS || m == LASHES { s.background } else { 0 }; // the skin fades into the background
        for h in 0..HUES {
            let color = match style {
                None => 0xFFFFFF, // the glint is always white
                Some(style) if !style.gradient => style.solid,
                Some(style) => {
                    let n = style.colors.len();
                    let f = (h * n as i32) as f32 / HUES as f32;
                    let i = f as usize;
                    mix(style.colors[i], style.colors[(i + 1) % n], smooth(f - i as f32))
                }
            };
            for l in 0..LEVELS {
                p[m << 14 | (h as usize) << 6 | l as usize] = if l < FULL_LEVEL {
                    mix(from, color, (l + 1) as f32 / FULL_LEVEL as f32)
                } else {
                    mix(color, 0xFFFFFF, (l + 1 - FULL_LEVEL) as f32 / 20.0)
                } as u32;
            }
        }
    }
    p
}

/// Cache of coloured cells: while the eye is still, only their hues are recalculated.
#[derive(Default)]
struct HueList(Vec<(i32, i32, f32)>); // number of the cell, its state without the hue, its place in the gradient

impl HueList {
    /// Gives a cell its hue and remembers the cell if its part has a gradient.
    #[inline]
    fn hued(&mut self, look: &Look, flow: &[f64; PARTS], index: usize, cell: i32, phase: f32) -> i32 {
        let mode = (cell >> 19) as usize;
        if cell == 0 || !look.coloured[mode] {
            return cell;
        }
        let phase = phase % HUES as f32;
        self.0.push((index as i32, cell, phase));
        let hue = (phase + flow[mode] as f32 * HUES as f32) as i32;
        cell | (if hue >= HUES { hue - HUES } else { hue }) << 11
    }
}

/// The characters on the screen and their picture.
struct Grid {
    cell_w: usize,
    cell_h: usize,
    cols: usize,
    rows: usize,
    atlas: Vec<u8>,
    /// Bits: glyph 0-4, brightness 5-10, hue 11-18, mode 19-21.
    state: Vec<i32>,
    canvas: Canvas,
    /// Changed cells: left, top, right, bottom.
    changed: [usize; 4],
}

const NOTHING: [usize; 4] = [usize::MAX, usize::MAX, 0, 0];

impl Grid {
    /// Shows another character in a cell.
    #[inline]
    fn put(&mut self, look: &Look, r: usize, c: usize, s: i32) {
        let index = r * self.cols + c;
        if self.state[index] == s {
            return;
        }
        self.state[index] = s;
        self.changed = [self.changed[0].min(c), self.changed[1].min(r), self.changed[2].max(c + 1), self.changed[3].max(r + 1)];

        let (mode, color) = ((s >> 19) as usize, look.palette[(s >> 5) as usize]);
        let back = if s == 0 || mode == LIDS || mode == LASHES { look.background as u32 } else { DARK };
        let (rb, g, back_rb, back_g) = (color & 0xFF00FF, color & 0xFF00, back & 0xFF00FF, back & 0xFF00);
        let (w, n, stride) = (self.cell_w, self.cell_w * self.cell_h, self.canvas.width as usize);
        let glyph = (s & 31) as usize * n;
        let start = r * self.cell_h * stride + c * w;
        let pixels = &mut self.canvas.pixels()[start..];
        for (to, from) in pixels.chunks_mut(stride).zip(self.atlas[glyph..glyph + n].chunks_exact(w)) {
            for (to, &a) in to.iter_mut().zip(from) {
                let a = a as u32 + (a as u32 >> 7); // 0..256
                *to = (rb * a + back_rb * (256 - a)) >> 8 & 0xFF00FF | (g * a + back_g * (256 - a)) >> 8 & 0xFF00;
            }
        }
    }
}

/// What the detailed looks need besides their tables: the skin that does not depend on the moving lids.
struct Detailed {
    art: Rc<Art>,
    skin: Vec<(f32, f32)>,
    /// How much brighter every character has to be to look as light as the densest one.
    glyph_level: [f32; GLYPHS.len()],
    // lids of the previous frame, as drawn
    lift: f32,
    open: f32,
}

pub struct Eye {
    place: Place,
    left: i32,
    top: i32,
    scale: f32,
    /// The eye centre inside the area, in pixels.
    middle_x: f32,
    middle_y: f32,
    grid: Grid,
    brush: Brush,
    xs: Vec<f32>,
    ys: Vec<f32>,
    upper: Vec<f32>,
    lower: Vec<f32>,
    angle: Vec<f32>,
    fibers: Rc<Vec<f32>>,
    detailed: Option<Detailed>,
    ball: HueList,
    skin: HueList,

    yaw: f32,
    pitch: f32,
    pupil: f32,
    drawn: (f32, f32, i32),
    next_hue: f64,
    /// The lids as they are drawn; None if the screen does not show the current settings yet.
    lids: Option<i32>,
    repaint: bool,
    /// Gradient phase of each part, 0..1.
    flow: [f64; PARTS],
    life: Life,
}

/// What the eye does by itself.
#[derive(Clone)]
struct Life {
    next_blink: f64,
    blink_start: Option<f64>,
    last_move: Option<f64>,
    last_cursor: Option<POINT>,
    next_glance: f64,
    glance: Option<(f32, f32)>,
    /// When the last reaction began.
    flinch: Option<f64>,
    reaction: i32,
    /// How far the reaction closes the lids.
    squeeze: f32,
    /// 0 awake, 1 asleep.
    doze: f32,
    random: Random,
}

impl Picture for Eye {
    type Look = Look;

    fn look(settings: Option<&Ini>) -> Look {
        Look::new(&Settings::read(settings))
    }

    fn same(a: &Look, b: &Look) -> bool {
        (a.kind, a.size, a.shift_x, a.shift_y) == (b.kind, b.size, b.shift_x, b.shift_y)
    }

    fn clicks(look: &Look) -> bool {
        look.clicks
    }

    fn create(place: Place, look: &Look, cell: i32) -> Option<Eye> {
        let (w, h) = (place.width(), place.height());
        if w < 64 || h < 64 {
            return None;
        }
        let art = Art::of(look.kind);
        let cell_h = match (cell, &art) {
            (1.., _) => cell,
            (_, Some(_)) => round(h as f64 / 144.0).max(7),
            (_, None) => round(h as f64 / 84.0).max(10),
        };
        let atlas = glyphs::build(GLYPHS, cell_h, cell_h, |_| 0)?;
        let (w, h, cell_w, cell_hf) = (w as f32, h as f32, atlas.cell_w as f32, cell_h as f32);
        let mut data = atlas.data;
        let glyph_level = if art.is_some() { fill(&mut data) } else { [0.0; GLYPHS.len()] };

        let (fit_w, fit_h) = art.as_ref().map_or((0.34, 0.60), |a| (a.fit_w, a.fit_h));
        let scale = (w * fit_w).min(h * fit_h) * look.size as f32 / 100.0;
        let middle_x = w * (0.5 + 0.4 * look.shift_x as f32 / 100.0);
        let middle_y = h * (0.5 - 0.4 * look.shift_y as f32 / 100.0);
        // the classic look takes only its own part of the screen, the detailed ones paint all of it
        let (mut l, mut t, mut r, mut b) = (0.0, 0.0, w, h);
        if art.is_none() {
            (l, r) = ((middle_x - HALF_W * scale).max(0.0), (middle_x + HALF_W * scale).min(w));
            (t, b) = ((middle_y - HALF_H * scale).max(0.0), (middle_y + HALF_H * scale).min(h));
        }
        let cols = (((r - l) / cell_w) as i32).max(1);
        let rows = (((b - t) / cell_hf) as i32).max(1);
        let (width, height) = (cols * atlas.cell_w as i32, rows * cell_h);
        let left = (l + (r - l - width as f32) / 2.0) as i32;
        let top = (t + (b - t - height as f32) / 2.0) as i32;

        let xs: Vec<f32> = (0..cols).map(|c| (left as f32 + (c as f32 + 0.5) * cell_w - middle_x) / scale).collect();
        let ys: Vec<f32> = (0..rows).map(|r| (middle_y - top as f32 - (r as f32 + 0.5) * cell_hf) / scale).collect();
        let (upper, lower) = xs.iter()
            .map(|&x| match &art {
                Some(art) => (art.upper(x), art.lower(x)),
                None => {
                    let a = x.abs().min(1.0);
                    (UP * (1.0 - powf(a, 2.3)), -LOW * (1.0 - powf(a, 2.0)))
                }
            })
            .unzip();
        let cells = || ys.iter().flat_map(|&y| xs.iter().map(move |&x| (x, y)));
        let angle = cells().map(|(x, y)| atan(y, x) as f32 / TAU + 0.5).collect();
        let detailed = art.map(|art| {
            let skin = cells().map(|(x, y)| art.skin(x, y)).map(|(light, hue)| (light, hue.clamp(0.0, 1.0))).collect();
            Detailed { art, skin, glyph_level, lift: 0.0, open: 0.0 }
        });

        Some(Eye {
            place,
            left,
            top,
            scale,
            middle_x,
            middle_y,
            brush: Brush::new(look.background),
            grid: Grid {
                cell_w: atlas.cell_w,
                cell_h: cell_h as usize,
                cols: cols as usize,
                rows: rows as usize,
                atlas: data,
                state: vec![-1; (cols * rows) as usize],
                canvas: Canvas::new(width, height)?,
                changed: NOTHING,
            },
            angle,
            xs,
            ys,
            upper,
            lower,
            fibers: fibers(),
            detailed,
            ball: HueList::default(),
            skin: HueList::default(),
            yaw: 0.0,
            pitch: 0.0,
            pupil: 0.4,
            drawn: (0.0, 0.0, 0),
            next_hue: 0.0,
            lids: None,
            repaint: true,
            flow: [0.0; PARTS],
            life: Life {
                next_blink: 2.5,
                blink_start: None,
                last_move: None,
                last_cursor: None,
                next_glance: 0.0,
                glance: None,
                flinch: None,
                reaction: 0,
                squeeze: 0.0,
                doze: 0.0,
                random: Random::new((place.area.left * 31 + place.area.top).wrapping_add(unsafe { GetTickCount() } as i32)),
            },
        })
    }

    fn go_on(&mut self, old: &Eye) {
        (self.yaw, self.pitch, self.pupil, self.flow) = (old.yaw, old.pitch, old.pupil, old.flow);
        self.life = old.life.clone();
    }

    fn place(&self) -> Place {
        self.place
    }

    fn stale(&self) -> bool {
        self.lids.is_none()
    }

    fn invalidate(&mut self, look: &Look) {
        self.grid.state.fill(-1);
        self.lids = None;
        self.repaint = true;
        self.brush = Brush::new(look.background);
    }

    fn frame(&mut self, look: &Look, tick: &Tick) -> f64 {
        let (now, dt) = (tick.now, tick.step);
        for (i, flow) in self.flow.iter_mut().enumerate() {
            *flow = if look.animated[i] { (*flow + dt as f64 / look.period[i]) % 1.0 } else { 0.0 };
        }
        let (center_x, center_y) = (self.place.area.left as f32 + self.middle_x, self.place.area.top as f32 + self.middle_y);
        let gaze = self.life.gaze(look, tick, &self.place.area, (center_x, center_y), self.scale);
        let (mut tx, mut ty) = (gaze.x, gaze.y);
        if let Some(d) = &self.detailed {
            (tx, ty) = (tx * d.art.gaze_x, ty * d.art.gaze_y);
        }
        let ease = 1.0 - expf(-dt / 0.065);
        let (mx, my) = (tx - self.yaw, ty - self.pitch);
        self.yaw += mx * ease;
        self.pitch += my * ease;
        let moving = mx * mx + my * my > 1e-5;
        if !moving {
            (self.yaw, self.pitch) = (tx, ty);
        }

        self.pupil += (gaze.pupil - self.pupil) * (1.0 - expf(-dt / if gaze.startled { 0.06 } else { 0.25 }));
        if (gaze.pupil - self.pupil).abs() < 0.001 {
            self.pupil = gaze.pupil;
        }

        let open = self.life.open(look, now, dt, gaze.startled);
        let open_q = (open * 48.0 + 0.5) as i32;
        let lift_steps = if self.detailed.is_some() { 60.0 } else { 90.0f32 };
        let lift_q = round((self.pitch * lift_steps) as f64);
        let key = Some(open_q * 1000 + lift_q);
        let skin_flows = look.animated[LIDS] || look.animated[LASHES];
        let (lids, all) = (key != self.lids, self.stale() || skin_flows);
        self.lids = key;
        let open = open_q as f32 / 48.0;
        let lift = 1.0 + lift_q as f32 / lift_steps * 0.5; // the upper lid follows the gaze

        let drawn = (self.yaw, self.pitch, (self.pupil * 100.0) as i32);
        let redraw = lids || drawn != self.drawn;
        if redraw {
            self.drawn = drawn;
            unsafe { GdiFlush() };
            self.ball.0.clear();
            if lids {
                self.skin.0.clear();
            }
            if self.detailed.is_some() { self.draw_detailed(look, open, lift, lids, all) } else { self.draw(look, open, lift, lids) }
            self.present();
        }
        if now >= self.next_hue {
            if !redraw && (look.animated[IRIS] || look.animated[WHITE]) {
                self.recolor(look, false);
            }
            if skin_flows {
                self.recolor(look, true);
            }
            self.next_hue = now + HUE_INTERVAL;
        }
        if self.repaint {
            self.repaint = false;
            unsafe {
                let screen = GetDC(self.place.window);
                self.paint_all(screen);
                ReleaseDC(self.place.window, screen);
            }
        }
        let life = &self.life;
        if moving || life.blink_start.is_some() || gaze.startled || life.squeeze > 0.0 || life.doze > 0.0 && life.doze < 1.0 {
            1.0 / 60.0
        } else if life.doze >= 1.0 && !skin_flows {
            0.1 // the eye sleeps and nothing on it moves
        } else {
            1.0 / 30.0
        }
    }

    fn paint_all(&self, dc: HDC) {
        let (w, h) = (self.place.width(), self.place.height());
        let (right, bottom) = (self.left + self.grid.canvas.width, self.top + self.grid.canvas.height);
        self.brush.fill(dc, 0, 0, w, self.top);
        self.brush.fill(dc, 0, bottom, w, h);
        self.brush.fill(dc, 0, self.top, self.left, bottom);
        self.brush.fill(dc, right, self.top, w, bottom);
        self.grid.canvas.blit(dc, self.left, self.top, self.grid.canvas.width, self.grid.canvas.height, 0, 0);
    }
}

/// Where the eye wants to look and how wide the pupil wants to be.
struct Gaze {
    x: f32,
    y: f32,
    pupil: f32,
    startled: bool,
}

impl Life {
    fn gaze(&mut self, look: &Look, tick: &Tick, area: &RECT, (center_x, center_y): (f32, f32), scale: f32) -> Gaze {
        let (now, dt) = (tick.now, tick.step);

        // --- sleep ---
        let rests = match (tick.cursor, self.last_cursor) {
            (Some(a), Some(b)) => (a.x, a.y) == (b.x, b.y),
            _ => false,
        };
        let last_move = match self.last_move {
            Some(t) if rests && !tick.click => t,
            _ => {
                self.last_cursor = tick.cursor.or(self.last_cursor);
                self.glance = None;
                self.next_glance = now + 4.0 + self.random.real() * 5.0;
                now
            }
        };
        self.last_move = Some(last_move);
        let sleepy = look.sleeps && now - last_move > SLEEP_AFTER;
        self.doze = (self.doze + if sleepy { dt / 3.0 } else { -dt / 0.35 }).clamp(0.0, 1.0);

        // --- gaze ---
        let (mut x, mut y, mut near) = (0.0, 0.0, 0.0);
        if let Some(c) = tick.cursor {
            let (dx, dy) = ((c.x as f32 - center_x) / scale, (center_y - c.y as f32) / scale);
            let d2 = dx * dx + dy * dy;
            let k = 0.62 / (0.42 + d2).sqrt();
            x = dx * k;
            y = dy * k * 0.62;
            near = 1.0 / (1.0 + d2 * 2.5);
        }
        // the cursor rests: from time to time the eye looks at something else
        if !look.glances || sleepy {
            self.glance = None;
        } else if now >= self.next_glance {
            let glancing = self.glance.is_none() || self.random.below(3) == 0;
            let to = ((self.random.real() - 0.5) as f32 * 1.1, (self.random.real() - 0.5) as f32 * 0.5);
            self.glance = glancing.then_some(to);
            self.next_glance = now + if glancing { 0.5 + self.random.real() * 1.4 } else { 3.0 + self.random.real() * 6.0 };
        }
        if let Some(to) = self.glance {
            (x, y) = to;
        }

        // --- reaction to a click ---
        if let Some(c) = tick.cursor.filter(|_| tick.click)
            && self.flinch.is_none_or(|t| now - t > 0.25)
            && (area.left..area.right).contains(&c.x)
            && (area.top..area.bottom).contains(&c.y)
        {
            self.flinch = Some(now);
            self.reaction = (self.reaction + 1 + self.random.below(REACTIONS - 1)) % REACTIONS; // never the same one twice in a row
        }
        let age = self.flinch.map(|t| now - t).filter(|&t| t < REACTION_TIME);
        if let Some(age) = age {
            let age = age as f32;
            if self.reaction == SCARE && age < 0.38 {
                x = if tick.cursor.is_some_and(|c| c.x as f32 > center_x) { -0.5 } else { 0.5 };
                y *= -0.6;
            }
            let shake = match self.reaction {
                TREMBLE => 0.42,
                SCARE => 0.16,
                _ => 0.0,
            } * expf(-age * 4.0);
            x += shake * sinf(age * 50.0);
            y += shake * 0.4 * sinf(age * 63.0);
        }

        // --- pupil: small when the cursor is near, large when it is far ---
        let pupil = if age.is_some() {
            if self.reaction == SCARE { 0.26 } else { 0.31 }
        } else if look.pupil_moves {
            0.49 - 0.14 * near + 0.012 * unsafe { math::sin(now * 1.7) } as f32
        } else {
            0.40
        };
        Gaze { x, y, pupil, startled: age.is_some() }
    }

    /// How far the lids are open, 0..1: blinking, reactions and sleep.
    fn open(&mut self, look: &Look, now: f64, dt: f32, startled: bool) -> f32 {
        let mut open = 1.0f32;
        if !look.blinks || self.doze > 0.0 {
            self.next_blink = now + if look.blinks { 1.0 } else { 2.5 };
        } else {
            self.next_blink = self.next_blink.min(now + 7.5 * look.blink_pace); // the pauses may have become shorter
        }
        if self.blink_start.is_none() && now >= self.next_blink {
            self.blink_start = Some(now);
        }
        if let Some(start) = self.blink_start {
            let p = (now - start) as f32 / 0.26;
            if p >= 1.0 {
                self.blink_start = None;
                self.next_blink = now + if self.random.below(6) == 0 { 0.12 } else { (2.5 + self.random.real() * 5.0) * look.blink_pace };
            } else {
                open = if p < 0.38 { 1.0 - smooth(p / 0.38) } else { smooth((p - 0.38) / 0.62) };
            }
        }
        let want = match self.reaction {
            _ if !startled || self.flinch.is_none_or(|t| now - t > 0.2) => 0.0,
            SQUINT => 0.45,
            SCARE => 0.3,
            _ => 0.15,
        };
        self.squeeze += (want - self.squeeze) * (1.0 - expf(-dt / if want > self.squeeze { 0.04 } else { 0.14 }));
        if want == 0.0 && self.squeeze < 0.005 {
            self.squeeze = 0.0;
        }
        open.min(1.0 - self.squeeze).min(1.0 - smooth(self.doze))
    }
}

/// Gaze direction g and the iris basis u, v.
struct Basis {
    g: (f32, f32, f32),
    u: (f32, f32),
    v: (f32, f32, f32),
}

impl Eye {
    fn basis(&self) -> Basis {
        let (cy, sy, cx, sx) = (cosf(self.pitch), sinf(self.pitch), cosf(self.yaw), sinf(self.yaw));
        Basis { g: (sx * cy, sy, cx * cy), u: (cx, -sx), v: (-sx * sy, cy, -cx * sy) }
    }

    /// Rows between two heights.
    fn rows_between(&self, high: f32, low: f32) -> std::ops::Range<usize> {
        let line = |y: f32| (self.ys[0] - y) * self.scale / self.grid.cell_h as f32;
        (line(high) as i32).max(0) as usize..((line(low) as i32).saturating_add(2).max(0) as usize).min(self.grid.rows)
    }

    /// The classic look.
    fn draw(&mut self, look: &Look, open: f32, lift: f32, lids: bool) {
        let Basis { g: (gx, gy, gz), u: (ux, uz), v: (vx, vy, vz) } = self.basis();
        let (iris_spread, white_spread) = (look.spread[IRIS], look.spread[WHITE]);
        let pupil = self.drawn.2 as f32 / 100.0;
        let (hx, hy) = (gx * BALL * 0.93 - 0.15, gy * BALL * 0.93 + 0.16); // glint
        let cos_iris = cosf(IRIS_R);
        let inv_ball = 1.0 / BALL;
        let line = self.grid.cell_h as f32 / self.scale;

        for c in 0..self.grid.cols {
            let (x, u0, l0) = (self.xs[c], self.upper[c], self.lower[c]);
            let shut = l0 * 0.62;
            let up = shut + (u0 * lift - shut) * open;
            let lo = shut + (l0 - shut) * open;
            let inside = x > -1.0 && x < 1.0;
            if !lids && (!inside || up <= lo) {
                continue;
            }
            for r in if lids { 0..self.grid.rows } else { self.rows_between(up, lo) } {
                let y = self.ys[r];
                let index = r * self.grid.cols + c;
                let mut s;
                if inside && y < up && y > lo {
                    let (px, py) = (x * inv_ball, y * inv_ball);
                    let pz = (1.0 - px * px - py * py).max(0.0).sqrt();
                    let cos = px * gx + py * gy + pz * gz;
                    let shade = ((up - y) * 7.0 + 0.25).min(1.0) * ((y - lo) * 9.0 + 0.45).min(1.0);

                    let (ex, ey) = ((x - hx) * 17.0, (y - hy) * 15.0);
                    let (fx, fy) = ((x - hx - 0.29) * 30.0, (y - hy + 0.31) * 26.0);
                    if ex * ex + ey * ey < 1.0 {
                        s = cell(15, 15, GLINT);
                    } else if fx * fx + fy * fy < 1.0 {
                        s = cell(11, 12, GLINT);
                    } else if cos > cos_iris {
                        let q = (2.0 - 2.0 * cos).max(0.0).sqrt() / 0.4072; // 0 centre, 1 edge
                        if q < pupil {
                            s = HOLLOW;
                        } else {
                            let a = atan(px * vx + py * vy + pz * vz, px * ux + pz * uz) as f32 / TAU + 0.5;
                            let (ai, qi) = ((a * 512.0) as usize & 511, ((q * 32.0) as usize).min(31));
                            let ring = (q - pupil) / (1.0 - pupil);
                            let mut lum = self.fibers[qi * 512 + ai];
                            let hue = (a + ring * 0.45) * iris_spread;
                            if ring < 0.16 {
                                lum *= 0.45 + ring * 3.4; // soft pupil edge
                            }
                            if ring > 0.86 {
                                lum *= 1.0 - (ring - 0.86) * 5.0; // dark outer ring
                            }
                            lum *= 0.35 + 0.65 * shade;
                            s = self.ball.hued(look, &self.flow, index, shaded(lum, IRIS), hue);
                        }
                    } else {
                        let mut lum = (0.20 + 0.50 * pz * pz) * shade;
                        let edge = (cos_iris - cos) * 14.0;
                        if edge < 1.0 {
                            lum *= 0.35 + 0.65 * edge; // shadow around the iris
                        }
                        s = self.ball.hued(look, &self.flow, index, shaded(lum, WHITE), (x * 0.32 + y * 0.45 + 2.0) * white_spread);
                    }
                    if s == 0 {
                        s = HOLLOW;
                    }
                } else if lids {
                    s = skin(x, y, (up, lo), open, (u0, l0), inside, line);
                    if s != 0 {
                        s = self.skin.hued(look, &self.flow, index, s, self.angle[index] * look.spread[(s >> 19) as usize]);
                    }
                } else {
                    continue;
                }
                self.grid.put(look, r, c, s);
            }
        }
    }

    /// A detailed look: tables of Art turned by the gaze, with the lids and lashes over them.
    /// `lids`: the lids have moved, so the skin near them has to be drawn too;
    /// `all`: draw every cell instead of only those the lids can reach.
    fn draw_detailed(&mut self, look: &Look, open: f32, lift: f32, lids: bool, all: bool) {
        let Some(d) = self.detailed.take() else { return };
        let art = &*d.art;
        let lift = art.lift * (lift - 1.0);
        let Basis { g: (gx, gy, _), u: (ux, uz), v: (vx, vy, vz) } = self.basis();
        let (inv_ball, to_iris) = (1.0 / art.ball, art.ball / art.iris);
        let (hx, hy) = (gx * art.ball * 0.92, gy * art.ball * 0.92);
        let hole = art.pupil + art.pupil_grow * (self.drawn.2 as f32 / 100.0 - 0.36) / 0.13;
        let inv_ring = 1.0 / (1.0 - hole);
        let (shade_up, shade_low, limb) = (1.0 / art.shade_up, 1.0 / art.shade_low, 1.0 / art.limb);
        let lash_scale = art::LASH_X as f32 / (art.right - art.left);
        let reach = art.lash_up.max(art.lash_low).max(art.edge) + 0.05;
        let shutting = open < 0.35;
        // a lash table at a height 0..1 above the edge of the lid
        let hair_at = |map: &[f32], height: f32, lash: usize| map[(height * art::LASH_Y as f32) as usize * art::LASH_X + lash];

        for c in 0..self.grid.cols {
            let (x, u0, l0) = (self.xs[c], self.upper[c], self.lower[c]);
            let inside = x > art.left && x < art.right;
            let body = ((u0 - l0) * 2.5).min(1.0);
            let shut = l0 + (u0 - l0) * 0.16;
            let up = shut + (u0 + lift * body - shut) * open;
            let lo = shut + (l0 - shut) * open;

            let rows = if !lids {
                if !inside || up <= lo {
                    continue;
                }
                self.rows_between(up, lo)
            } else if !all {
                // cells farther than the lashes reach keep their picture
                if !inside {
                    continue;
                }
                let before = shut + (u0 + d.lift * body - shut) * d.open;
                self.rows_between(up.max(before) + reach, l0 - reach)
            } else {
                0..self.grid.rows
            };
            let lash = (((x - art.left) * lash_scale) as i32).clamp(0, art::LASH_X as i32 - 1) as usize;
            let along = lash as f32 / art::LASH_X as f32;
            let (white_hue, lash_hue) = (along * look.turn[WHITE], along * look.turn[LASHES]);

            for r in rows {
                let y = self.ys[r];
                let index = r * self.grid.cols + c;
                let mut s;
                if inside && y < up && y > lo {
                    let (px, py) = (x * inv_ball, y * inv_ball);
                    let pz = (1.0 - px * px - py * py).max(0.0).sqrt();
                    let (lu, lv) = (px * ux + pz * uz, px * vx + py * vy + pz * vz); // position on the eyeball
                    let (iu, iv) = (lu * to_iris, lv * to_iris);
                    let q = (iu * iu + iv * iv).sqrt();
                    let (a1, a2) = (((up - y) * shade_up).min(1.0), ((y - lo) * shade_low).min(1.0));
                    let shade = (0.12 + 0.88 * smooth(a1)) * (0.35 + 0.65 * a2);
                    let (mut mode, mut lum, mut hue);
                    if q < 1.0 {
                        (mode, lum, hue) = (IRIS, 0.0, 0.0);
                        let ring = (q - hole) * inv_ring;
                        let edge = ring * 22.0 + 0.4; // 0 in the pupil, 1 outside
                        if edge > 0.0 {
                            let ai = ((atan(iv, iu) / TAU as f64 + 1.0) * art::ANGLES as f64) as usize & (art::ANGLES - 1);
                            let k = ((ring * art::RINGS as f32) as i32).clamp(0, art::RINGS as i32 - 1) as usize * art::ANGLES + ai;
                            lum = art.iris_light[k] * edge.min(1.0) * (1.0 + art.caustic * (0.75 * iu - 0.65 * iv)) * shade;
                            hue = art.iris_hue[k] * look.turn[IRIS];
                        }
                    } else {
                        let i = (((lu + 1.0) * 0.5 * art::BALL_W as f32) as usize).min(art::BALL_W - 1);
                        let j = (((lv + 1.0) * 0.5 * art::BALL_H as f32) as usize).min(art::BALL_H - 1);
                        (mode, hue) = (WHITE, white_hue);
                        lum = (art.white_low + art.white_high * pz * pz * pz) * art.white[j * art::BALL_W + i] * shade;
                        let away = (q - 1.0) * limb;
                        if away < 1.0 {
                            lum *= 0.12 + 0.88 * smooth(away);
                        }
                    }

                    for g in art.glints {
                        let (ex, ey) = ((x - hx - g.x) / g.w, (y - hy - g.y) / g.h);
                        let (ex, ey) = (ex * ex, ey * ey);
                        let e = if g.window { ex * ex + ey * ey } else { ex + ey };
                        if e >= 1.0 {
                            continue;
                        }
                        let light = g.light * ((1.0 - e) * 2.5).min(1.0);
                        if light > 0.45 && light > lum {
                            (mode, lum, hue) = (GLINT, light, 0.0);
                        } else {
                            lum += light * 0.6;
                        }
                    }
                    s = d.tone(lum, mode);
                    if s == 0 {
                        s = HOLLOW;
                    } else if mode != GLINT {
                        s = self.ball.hued(look, &self.flow, index, s, hue);
                    }
                } else if lids {
                    let (rest, hue) = d.skin[index];
                    let (mut mode, mut lum, mut hue) = (LIDS, rest, hue * look.turn[LIDS]);
                    if inside {
                        let (over, under, mut hair) = (y - up, lo - y, 0.0);
                        if over >= 0.0 {
                            if over < art.edge {
                                lum *= 0.25 + 0.75 * over / art.edge;
                            }
                            if !shutting && over < art.lash_up {
                                hair = hair_at(&art.upper_lash, over / art.lash_up, lash);
                            }
                        } else if under >= 0.0 {
                            if under < art.rim_width {
                                let t = under / art.rim_width;
                                lum = lum.max(art.rim * 4.0 * t * (1.0 - t) * (0.45 + rest * 1.4) * (0.4 + 0.6 * body));
                            }
                            if shutting && under < art.lash_up {
                                hair = hair_at(&art.upper_lash, under / art.lash_up, lash);
                            } else if under < art.lash_low {
                                hair = 0.8 * hair_at(&art.lower_lash, under / art.lash_low, lash);
                            }
                        }
                        if hair > 0.05 {
                            lum = lum * (1.0 - hair) + art.lash_light * hair;
                            if hair > 0.4 {
                                (mode, hue) = (LASHES, lash_hue);
                            }
                        }
                    }
                    s = d.tone(lum, mode);
                    if s != 0 {
                        s = self.skin.hued(look, &self.flow, index, s, hue);
                    }
                } else {
                    continue;
                }
                self.grid.put(look, r, c, s);
            }
        }
        self.detailed = Some(Detailed { lift, open, ..d });
    }

    /// Cheap frame: same shape, only the gradient has moved.
    fn recolor(&mut self, look: &Look, skin: bool) {
        unsafe { GdiFlush() };
        let shift = self.flow.map(|f| f as f32 * HUES as f32);
        for &(index, base, phase) in &if skin { &self.skin } else { &self.ball }.0 {
            let mut hue = (phase + shift[(base >> 19) as usize]) as i32;
            if hue >= HUES {
                hue -= HUES;
            }
            let index = index as usize;
            self.grid.put(look, index / self.grid.cols, index % self.grid.cols, base | hue << 11);
        }
        self.present();
    }

    /// Copies only the changed rectangle of cells to the screen.
    fn present(&mut self) {
        let [l, t, r, b] = std::mem::replace(&mut self.grid.changed, NOTHING);
        if r == 0 || self.repaint {
            return; // all of it is copied at the end of the frame
        }
        let (w, h) = (self.grid.cell_w, self.grid.cell_h);
        let [x, y, width, height] = [l * w, t * h, (r - l) * w, (b - t) * h].map(|v| v as i32);
        unsafe {
            let screen = GetDC(self.place.window);
            self.grid.canvas.blit(screen, self.left + x, self.top + y, width, height, x, y);
            ReleaseDC(self.place.window, screen);
        }
    }

    /// New position on the screen (same size).
    pub fn move_to(&mut self, area: RECT) {
        self.place.area = area;
    }
}

impl Detailed {
    /// Picks the character and its brightness so that together they give the wanted tone.
    #[inline]
    fn tone(&self, lum: f32, mode: usize) -> i32 {
        if lum < 0.012 {
            return 0;
        }
        let lum = lum.min(1.3);
        let glyph = (1 + (lum * 14.5) as i32).min(15);
        let level = (lum * FULL_LEVEL as f32 * self.glyph_level[glyph as usize]) as i32;
        glyph | level.min(LEVELS - 1) << 5 | (mode as i32) << 19
    }
}

/// Detailed looks: the cell behind a character glows faintly in its colour, which hides the gaps between lines.
/// Returns how much brighter every character has to be to look as light as the densest one.
fn fill(atlas: &mut [u8]) -> [f32; GLYPHS.len()] {
    const GLOW: f32 = 0.34;
    let n = atlas.len() / GLYPHS.len();
    let mut weight = [0.0; GLYPHS.len()];
    for (glyph, weight) in atlas.chunks_exact_mut(n).zip(&mut weight).skip(1) {
        let mut sum = 0.0;
        for a in glyph {
            let v = GLOW + (1.0 - GLOW) * *a as f32 / 255.0;
            *a = (v * 255.0) as u8;
            sum += v;
        }
        *weight = sum / n as f32;
    }
    std::array::from_fn(|g| if g == 0 { 0.0 } else { weight[15] / weight[g] })
}

/// A cell of the skin around the eye in the classic look. `line` is the height of one line of characters.
fn skin(x: f32, y: f32, (up, lo): (f32, f32), open: f32, (u0, l0): (f32, f32), inside: bool, line: f32) -> i32 {
    let (ax, body) = (x.abs(), (1.0 - x * x).max(0.0));
    let mut lum = 0.0;
    if inside {
        // lashes point up while the eye is open and down when it is closed
        let dir = if open > 0.35 { 1.0 } else { -1.0 };
        let d = (y - up) * dir;
        let len = (0.13 + 0.08 * ax) * (body * 5.0).min(1.0);
        if d > 0.0 && d < len && (dir > 0.0 || y < lo) {
            let root = x - x * d * 1.5;
            let f = root * 17.0;
            let f = f - f.floor();
            if (f - 0.5).abs() < 0.20 - 0.11 * d / len {
                let glyph = if ax < 0.16 { BAR } else if (x > 0.0) == (dir > 0.0) { SLASH } else { BACKSLASH };
                return cell(glyph, 15 - (4.0 * d / len) as i32, LASHES);
            }
        }

        if y >= up && (y - up).abs() < line {
            return cell(14, 14, LIDS); // upper lid edge
        }
        if y <= lo && (y - lo).abs() < line {
            return cell(8, 10, LIDS); // lower lid edge
        }

        let crease = u0 + 0.05 + 0.10 * body.sqrt();
        if y > up && y < crease {
            let k = (y - up) / (crease - up).max(0.02);
            lum = (0.11 + 0.17 * sinf(k.min(1.0) * 3.1)) * (0.45 + 0.55 * body);
        } else if y >= crease {
            let k = y - crease;
            if k < line {
                return cell(6, 9, LIDS); // lid crease
            }
            lum = 0.23 * (1.0 - k / 0.17) * (0.35 + 0.65 * body);
        } else if y < lo {
            let k = lo - y;
            lum = if k < 0.05 { 0.30 * (0.5 + 0.5 * body) } else { 0.20 * (1.0 - (l0 - y) / 0.32) * (0.3 + 0.7 * body) };
        }
    } else {
        let (k, m) = ((ax - 1.0) / 0.20, y.abs() / 0.16);
        lum = 0.17 * (1.0 - k).max(0.0) * (1.0 - m * m).max(0.0);
    }
    if lum < 0.05 { 0 } else { shaded(lum, LIDS) }
}

/// A character for a brightness in the classic look.
fn shaded(lum: f32, mode: usize) -> i32 {
    if lum <= 0.03 {
        return 0;
    }
    let lum = lum.min(1.0);
    cell((lum * 15.0 + 0.5) as i32, (4 + (lum * 12.0) as i32).min(15), mode)
}

/// The classic look uses 16 levels of brightness.
fn cell(glyph: i32, level: i32, mode: usize) -> i32 {
    if glyph == 0 { 0 } else { glyph | (level * 3 + 2) << 5 | (mode as i32) << 19 }
}

/// Iris fibres of the classic look: noise by angle, slightly bent along the radius.
fn fibers() -> Rc<Vec<f32>> {
    thread_local!(static TABLE: Rc<Vec<f32>> = Rc::new(build_fibers()));
    TABLE.with(Rc::clone)
}

fn build_fibers() -> Vec<f32> {
    let mut random = Random::new(7);
    let a: [f32; 64] = std::array::from_fn(|_| random.real() as f32);
    let b: [f32; 128] = std::array::from_fn(|_| random.real() as f32);
    let noise = |v: &[f32], x: f32| {
        let i = x.floor() as i32;
        let (f, n) = (smooth(x - i as f32), v.len() as i32);
        v[i.rem_euclid(n) as usize] * (1.0 - f) + v[(i + 1).rem_euclid(n) as usize] * f
    };
    (0..32 * 512)
        .map(|k| {
            let (r, i) = ((k / 512) as f32 / 31.0, k % 512);
            let u = i as f32 / 512.0 + 0.012 * sinf(r * 9.0);
            let n = 0.6 * noise(&a, u * 64.0) + 0.4 * noise(&b, u * 128.0);
            let ring = unsafe { math::exp(-math::pow(((r - 0.62) / 0.09) as f64, 2.0)) } as f32;
            0.42 + 0.58 * n + 0.16 * ring
        })
        .collect()
}
