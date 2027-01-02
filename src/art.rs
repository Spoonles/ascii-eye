//! Detailed looks of the eye: their shape and the functions that paint them.
//! The slow functions run once and fill tables; eye.rs only reads the tables in every frame.
//! Lengths are in halves of the eye width, (0, 0) is the iris centre and the middle of the screen, y goes up.
//! Every painted point gets a brightness (0..1, up to 1.3 for shine) and a position in the
//! colours of its part (0 is the first colour, 1 the last), so the user can recolour any look.

use crate::settings::Kind;
use common::math::{self, cosf, expf, logf, powf, sinf, smooth};
use common::random::Random;
use std::cell::RefCell;
use std::rc::Rc;

// iris table
pub const ANGLES: usize = 1024;
pub const RINGS: usize = 96;
// table of the white, covers -1..1 of the eyeball
pub const BALL_W: usize = 384;
pub const BALL_H: usize = 192;
// lash tables
pub const LASH_X: usize = 2048;
pub const LASH_Y: usize = 48;

const TURN: f32 = 6.2831853;

/// Bright spot on the cornea. Positions are relative to the iris centre.
pub struct Glint {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub light: f32,
    /// A rounded rectangle instead of an ellipse.
    pub window: bool,
}

const fn glint(x: f32, y: f32, w: f32, h: f32, light: f32, window: bool) -> Glint {
    Glint { x, y, w, h, light, window }
}

/// Smooth curve through given points (monotone between them, so it has no waves of its own).
struct Curve {
    points: &'static [(f32, f32)],
    slope: Vec<f32>,
}

impl Curve {
    fn new(points: &'static [(f32, f32)]) -> Curve {
        let n = points.len();
        let rise = |i: usize| (points[i + 1].1 - points[i].1) / (points[i + 1].0 - points[i].0);
        let slope = (0..n)
            .map(|i| {
                if i == 0 {
                    return rise(0);
                }
                let a = rise(i - 1);
                if i == n - 1 {
                    return a;
                }
                let b = rise(i);
                if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
            })
            .collect();
        Curve { points, slope }
    }

    fn at(&self, v: f32) -> f32 {
        let p = self.points;
        let n = p.len();
        if v <= p[0].0 {
            return p[0].1;
        }
        if v >= p[n - 1].0 {
            return p[n - 1].1;
        }
        let i = (0..n - 2).find(|&i| v <= p[i + 1].0).unwrap_or(n - 2);
        let w = p[i + 1].0 - p[i].0;
        let t = (v - p[i].0) / w;
        let u = 1.0 - t;
        p[i].1 * (1.0 + 2.0 * t) * u * u + p[i + 1].1 * t * t * (3.0 - 2.0 * t) + w * self.slope[i] * t * u * u
            - w * self.slope[i + 1] * t * t * u
    }
}

/// Human eye in the dark: warm light from the left, cold from the right.
#[rustfmt::skip]
const UPPER: &[(f32, f32)] = &[
    (-0.93, -0.040), (-0.80, 0.070), (-0.61, 0.180), (-0.40, 0.265), (-0.20, 0.318), (0.0, 0.335),
    (0.18, 0.322), (0.33, 0.290), (0.52, 0.232), (0.67, 0.180), (0.85, 0.115), (1.07, 0.060),
];
#[rustfmt::skip]
const LOWER: &[(f32, f32)] = &[
    (-0.93, -0.040), (-0.87, -0.074), (-0.76, -0.096), (-0.61, -0.160), (-0.34, -0.255), (0.0, -0.312),
    (0.20, -0.318), (0.47, -0.262), (0.73, -0.145), (0.94, -0.027), (1.07, 0.060),
];

pub struct Art {
    /// A spiral galaxy instead of the iris and stars around it.
    galaxy: bool,

    // shape
    /// Half width of the eye as a part of the screen width and height.
    pub fit_w: f32,
    pub fit_h: f32,
    /// Corners.
    pub left: f32,
    pub right: f32,
    /// Radius of the eyeball and of the iris.
    pub ball: f32,
    pub iris: f32,
    /// How far the eye turns, how much the lid follows.
    pub gaze_x: f32,
    pub gaze_y: f32,
    pub lift: f32,
    pub pupil: f32,
    pub pupil_grow: f32,
    upper: Curve,
    lower: Curve,

    // light
    /// Brightness of the white at the edge and in the middle.
    pub white_low: f32,
    pub white_high: f32,
    /// Depth of the shadows of the lids on the eyeball.
    pub shade_up: f32,
    pub shade_low: f32,
    /// Light gathered on the side of the iris opposite to the lamp.
    pub caustic: f32,
    /// Width of the shadow around the iris.
    pub limb: f32,
    pub glints: &'static [Glint],

    // moving parts of the skin
    /// Soft dark line on the edge of the upper lid.
    pub edge: f32,
    /// Wet edge of the lower lid.
    pub rim: f32,
    pub rim_width: f32,
    pub lash_up: f32,
    pub lash_low: f32,
    pub lash_light: f32,

    // tables
    pub iris_light: Vec<f32>,
    pub iris_hue: Vec<f32>,
    pub white: Vec<f32>,
    pub upper_lash: Vec<f32>,
    pub lower_lash: Vec<f32>,
    /// Points of both lids.
    outline: Vec<(f32, f32)>,
}

thread_local!(static LAST: RefCell<Option<(Kind, Rc<Art>)>> = const { RefCell::new(None) }); // only one: the tables take 2 MB

impl Art {
    /// None for the classic look, which is drawn in its own way.
    pub fn of(kind: Kind) -> Option<Rc<Art>> {
        if kind == Kind::Classic {
            LAST.set(None);
            return None;
        }
        if let Some(art) = LAST.with_borrow(|l| l.as_ref().filter(|l| l.0 == kind).map(|l| l.1.clone())) {
            return Some(art);
        }
        let art = Rc::new(Art::new(kind == Kind::Galaxy));
        LAST.set(Some((kind, art.clone())));
        Some(art)
    }

    fn new(galaxy: bool) -> Art {
        static HUMAN: [Glint; 4] = [
            glint(-0.125, 0.105, 0.046, 0.036, 0.74, true),
            glint(-0.056, 0.112, 0.013, 0.032, 0.62, false),
            glint(0.012, 0.082, 0.014, 0.014, 1.1, false),
            glint(0.150, -0.140, 0.030, 0.012, 0.30, false),
        ];
        static GALAXY: [Glint; 3] = [
            glint(-0.15, 0.14, 0.024, 0.024, 1.2, false),
            glint(-0.15, 0.14, 0.070, 0.0055, 0.9, false),
            glint(-0.15, 0.14, 0.0045, 0.085, 0.9, false),
        ];
        let pick = |human: f32, other: f32| if galaxy { other } else { human };
        let mut art = Art {
            galaxy,
            fit_w: 0.42,
            fit_h: 0.78,
            left: -0.93,
            right: 1.07,
            ball: 1.12,
            iris: pick(0.386, 0.42),
            gaze_x: 0.85,
            gaze_y: 0.9,
            lift: 0.25,
            pupil: pick(0.33, 0.20),
            pupil_grow: pick(0.08, 0.10),
            upper: Curve::new(UPPER),
            lower: Curve::new(LOWER),
            white_low: pick(0.14, 0.05),
            white_high: pick(0.54, 0.55),
            shade_up: 0.15,
            shade_low: 0.07,
            caustic: pick(0.18, 0.0),
            limb: 0.13,
            glints: if galaxy { &GALAXY } else { &HUMAN },
            edge: 0.03,
            rim: pick(0.90, 0.70),
            rim_width: 0.024,
            lash_up: 0.30,
            lash_low: 0.07,
            lash_light: pick(0.40, 0.60),
            iris_light: Vec::with_capacity(ANGLES * RINGS),
            iris_hue: Vec::with_capacity(ANGLES * RINGS),
            white: Vec::with_capacity(BALL_W * BALL_H),
            upper_lash: vec![0.0; LASH_X * LASH_Y],
            lower_lash: vec![0.0; LASH_X * LASH_Y],
            outline: Vec::new(),
        };
        for r in 0..RINGS {
            for a in 0..ANGLES {
                let (r, a) = ((r as f32 + 0.5) / RINGS as f32, a as f32 / ANGLES as f32);
                let (light, hue) = if galaxy { galaxy_iris(r, a) } else { human_iris(r, a) };
                art.iris_light.push(light.max(0.0));
                art.iris_hue.push(clamp(hue));
            }
        }
        for j in 0..BALL_H {
            for i in 0..BALL_W {
                let (x, y) = (2.0 * i as f32 / BALL_W as f32 - 1.0, 2.0 * j as f32 / BALL_H as f32 - 1.0);
                art.white.push(if galaxy { galaxy_white(x, y) } else { human_white(x, y) });
            }
        }
        art.paint_lashes();
        // denser at the corners, where the curves are steep
        art.outline = (0..=2 * STEPS)
            .map(|i| {
                let turn = unsafe { math::cos(std::f64::consts::PI * i as f64 / STEPS as f64) } as f32;
                let x = (art.left + art.right) * 0.5 - (art.right - art.left) * 0.5 * turn;
                (x, if i <= STEPS { art.upper(x) } else { art.lower(x) })
            })
            .collect();
        art
    }

    pub fn upper(&self, x: f32) -> f32 {
        self.upper.at(x)
    }

    pub fn lower(&self, x: f32) -> f32 {
        self.lower.at(x)
    }

    /// Skin at a point, also under the open lids: it shows when they close. Gives the brightness and the hue.
    pub fn skin(&self, x: f32, y: f32) -> (f32, f32) {
        let (light, hue) = self.human_skin(x, y);
        if !self.galaxy {
            return (light, hue);
        }
        let d = self.away(x, y).max(0.0);
        let haze = step(0.45, 0.85, cloud(x * 2.2 + 10.0, y * 2.8 + 10.0)) * cloud(x * 9.0, y * 9.0 + 4.0);
        let veil = 0.42 * haze * expf(-d / 0.55);
        let stars = stars(x * 15.0, y * 15.0, 0.20, 0.10) * step(0.10, 0.25, d);
        let edge = 1.0 - step(0.8, 1.9, x * x * 0.55 + y * y * 1.9);
        (0.85 * light + (veil + 0.75 * stars) * edge, hue)
    }

    fn human_skin(&self, x: f32, y: f32) -> (f32, f32) {
        let (u, l, along) = (self.upper(x), self.lower(x), self.along(x));
        let (body, outside) = (clamp((u - l) / 0.62), (self.left - x).max(x - self.right).max(0.0));
        let grain = 0.6 * noise(x * 105.0, y * 105.0, 0) + 0.4 * noise(x * 48.0, y * 48.0 + 8.0, 0);
        let warm = 1.0 - 0.45 * step(0.15, 0.80, along); // the lamp is on the left

        // both folds run on past the corners and sink into the dark
        let crease = u + 0.020 + 0.100 * root(body) - outside * 0.25;
        let k = y - crease;
        let mut light;
        if if outside > 0.0 { y > (u + l) * 0.5 || k > -0.10 } else { y > l } {
            let t = clamp((y - u) / (crease - u).max(0.02));
            let lid = between(0.22, 0.50, t) * (0.65 + 0.35 * warm);
            let ridge = (0.90 * expf(-(k - 0.012).max(0.0) / 0.030) + 0.12 * expf(-k.max(0.0) / 0.14)) * warm;
            light = between(lid, ridge, step(-0.004, 0.018, k));
            light *= 1.0 - 0.93 * bell(k, 0.0, 0.013);
        } else {
            let (b, groove) = (l - outside * 0.10 - y, 0.075 + 0.030 * (1.0 - along));
            light = (0.34 * bell(b, 0.036, 0.030) + 0.13 * expf(-(b - groove).max(0.0) / 0.10)) * (0.75 + 0.25 * warm);
            light *= 1.0 - 0.75 * bell(b, groove, 0.014);
        }
        light *= (0.45 + 1.10 * grain) * expf(-outside / 0.10);
        (light, along + 0.10 * (grain - 0.5))
    }

    fn paint_lashes(&mut self) {
        let mut rnd = Random::new(5);
        for i in 0..84 {
            // long lashes stand at the outer corner, the inner half has only short thin ones
            let s = (i as f32 + rnd.real() as f32) / 84.0;
            let (x, far) = (between(self.left + 0.10, self.right - 0.10, s), step(0.40, 0.85, s));
            let length = between(0.16, 0.95, far) * (0.60 + 0.40 * rnd.real() as f32) * step(0.0, 0.15, s);
            let lean = between(-0.06, 0.16, s) + 0.05 * (rnd.real() - 0.5) as f32;
            hair(&mut self.upper_lash, (self.left, self.right), x, length, lean, between(-0.02, 0.10, s), 0.0030);
        }
        for i in 0..50 {
            let s = (i as f32 + rnd.real() as f32) / 50.0;
            let x = between(self.left + 0.30, self.right - 0.05, s);
            let length = 0.45 + 0.55 * rnd.real() as f32;
            hair(&mut self.lower_lash, (self.left, self.right), x, length, between(-0.02, 0.05, s), 0.02, 0.0028);
        }
    }

    /// Distance from the edge of the open eye; negative inside.
    fn away(&self, x: f32, y: f32) -> f32 {
        let mut best = 1e9f32;
        for p in self.outline.windows(2) {
            let ((ax, ay), (bx, by)) = (p[0], (p[1].0 - p[0].0, p[1].1 - p[0].1));
            let t = clamp(((x - ax) * bx + (y - ay) * by) / (bx * bx + by * by + 1e-9));
            let (dx, dy) = (x - ax - bx * t, y - ay - by * t);
            best = best.min(dx * dx + dy * dy);
        }
        best = root(best);
        if x > self.left && x < self.right && y < self.upper(x) && y > self.lower(x) { -best } else { best }
    }

    /// Position between the corners, 0..1.
    fn along(&self, x: f32) -> f32 {
        clamp((x - self.left) / (self.right - self.left))
    }
}

const STEPS: usize = 40;

/// One hair in a lash table: it leans, bends and gets thinner towards the tip. `length` is 0..1 of the longest lash.
fn hair(map: &mut [f32], (left, right): (f32, f32), x: f32, length: f32, lean: f32, bend: f32, width: f32) {
    let unit = LASH_X as f32 / (right - left);
    for (j, line) in map.as_chunks_mut::<LASH_X>().0.iter_mut().enumerate() {
        let t = (j as f32 + 0.5) / LASH_Y as f32;
        if t > length {
            return;
        }
        let centre = (x + lean * t + bend * t * t - left) * unit;
        let (half, soft) = (width * powf(1.0 - t / length, 0.7) * unit, 0.003 * unit);
        let first = ((centre - half - soft) as i32).max(0) as usize;
        for (i, to) in line.iter_mut().enumerate().skip(first).take_while(|(i, _)| *i as f32 <= centre + half + soft) {
            let v = clamp((half - (i as f32 - centre).abs()) / soft + 0.6) * (1.0 - 0.55 * t / length);
            *to = to.max(v);
        }
    }
}

// ---------- painters ----------

fn human_iris(r: f32, a: f32) -> (f32, f32) {
    let wave = a + 0.004 * sinf(r * 9.0 + a * 40.0 * TURN);
    let (broad, fine) = (noise(wave * 96.0, r * 1.1, 96), noise(wave * 230.0 + 40.0, r * 1.8, 230));
    let fibre = step(0.30, 0.80, 0.55 * broad + 0.45 * fine);
    let gaps = step(0.20, 0.62, noise(a * 38.0, r * 1.1 + 5.0, 38));

    // ragged amber crown around the pupil
    let edge = 0.06 + 0.30 * noise(a * 34.0, 2.5, 34) + 0.20 * noise(a * 120.0, 7.5, 120);
    let crown = 1.0 - step(edge - 0.07, edge + 0.09, r);
    let flakes = step(0.32, 0.72, 0.5 * noise(a * 110.0, r * 13.0, 110) + 0.5 * noise(a * 210.0, r * 6.0 + 3.0, 210));

    let cold = ((0.07 + 1.40 * fibre) * (0.16 + 0.98 * gaps) * (1.0 - 0.25 * r)).min(1.02);
    let warm = ((0.12 + 1.15 * flakes) * (0.26 + 0.80 * gaps)).min(1.04);
    let mut light = between(cold, warm, crown);
    light *= 0.25 + 0.75 * step(0.0, 0.10, r);
    light *= 1.0 - 0.97 * step(0.72, 0.97, r);
    let hue = between(0.50 + 0.45 * step(0.35, 1.0, r) + 0.12 * (0.5 - fine), 0.22 * noise(a * 60.0, r * 7.0, 60), crown);
    (light, hue)
}

fn human_white(x: f32, y: f32) -> f32 {
    let grain = 0.80 + 0.40 * noise(x * 150.0, y * 150.0, 0);
    // thin vessels, denser towards the corners
    let (path, more) = ((cloud(x * 5.0 + 3.0, y * 11.0) - 0.5).abs(), step(0.35, 0.95, x.abs()));
    grain * (1.0 - 0.45 * more * (1.0 - step(0.0, 0.022, path))) * (0.88 + 0.24 * cloud(x * 4.0, y * 4.0))
}

fn galaxy_iris(r: f32, a: f32) -> (f32, f32) {
    let (x, y) = ((0.22 + r) * cosf(a * TURN), (0.22 + r) * sinf(a * TURN));
    let (dust, fine) = (cloud(x * 6.0 + 20.0, y * 6.0 + 20.0), cloud(x * 17.0 + 40.0, y * 17.0));
    let arm = 0.5 + 0.5 * cosf(TURN * (2.0 * a - 0.95 * logf(r + 0.10) + 0.35 * (dust - 0.5)));
    let arm = powf(arm, 1.8);
    let mut light = 0.07 + 1.05 * arm * (0.25 + 0.95 * step(0.30, 0.72, 0.6 * dust + 0.4 * fine)) * (1.05 - 0.55 * r);
    light += 0.85 * expf(-r / 0.09) + 1.2 * stars(x * 24.0 + 60.0, y * 24.0 + 60.0, 0.22, 0.16);
    light *= 1.0 - 0.97 * step(0.80, 1.0, r);
    (light, 0.95 * r + 0.35 * (0.5 - dust) + 0.12 * (1.0 - arm))
}

fn galaxy_white(x: f32, y: f32) -> f32 {
    0.12 + 0.50 * step(0.42, 0.80, cloud(x * 4.0, y * 5.0 + 30.0)) * cloud(x * 14.0, y * 14.0) + 2.0 * stars(x * 26.0, y * 26.0, 0.30, 0.15)
}

/// Points of light of different brightness, about one in every few squares.
fn stars(x: f32, y: f32, density: f32, size: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let h = hash(i + 211, j + 97);
    if h > density {
        return 0.0;
    }
    let (dx, dy) = (x - i as f32 - 0.3 - 0.4 * hash(i, j + 5), y - j as f32 - 0.3 - 0.4 * hash(i + 5, j));
    expf(-(dx * dx + dy * dy) / (size * size)) * (0.35 + 0.95 * h / density)
}

// ---------- tools for the painters ----------

fn clamp(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn between(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn root(v: f32) -> f32 {
    v.max(0.0).sqrt()
}

/// 0 below a, 1 above b, smooth between.
fn step(a: f32, b: f32, v: f32) -> f32 {
    smooth(clamp((v - a) / (b - a)))
}

fn bell(v: f32, centre: f32, width: f32) -> f32 {
    let t = (v - centre) / width;
    expf(-t * t)
}

fn hash(x: i32, y: i32) -> f32 {
    let h = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) as u32;
    let h = (h ^ h >> 13).wrapping_mul(1274126177);
    ((h ^ h >> 16) & 0xFFFF) as f32 / 65535.0
}

/// Smooth noise 0..1. A period makes it repeat along x, which closes a ring without a seam.
fn noise(x: f32, y: f32, period: i32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (smooth(x - i as f32), smooth(y - j as f32));
    let (i, k) = if period > 0 { (i.rem_euclid(period), (i + 1).rem_euclid(period)) } else { (i, i + 1) };
    between(between(hash(i, j), hash(k, j), fx), between(hash(i, j + 1), hash(k, j + 1), fx), fy)
}

fn cloud(x: f32, y: f32) -> f32 {
    0.53 * noise(x, y, 0) + 0.29 * noise(x * 2.1 + 5.0, y * 2.1, 0) + 0.18 * noise(x * 4.3, y * 4.3 + 9.0, 0)
}
