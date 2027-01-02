//! Mathematics from the C library of Windows: the one that comes with the compiler is slower and rounds the last digit differently.

crate::dynamic!("ucrtbase.dll", "C", {
    fn sin(x: f64) -> f64 = x.sin();
    fn cos(x: f64) -> f64 = x.cos();
    fn exp(x: f64) -> f64 = x.exp();
    fn log(x: f64) -> f64 = x.ln();
    fn pow(x: f64, y: f64) -> f64 = x.powf(y);
    fn atan2(y: f64, x: f64) -> f64 = y.atan2(x);
});

pub fn sinf(x: f32) -> f32 {
    unsafe { sin(x as f64) as f32 }
}

pub fn cosf(x: f32) -> f32 {
    unsafe { cos(x as f64) as f32 }
}

pub fn expf(x: f32) -> f32 {
    unsafe { exp(x as f64) as f32 }
}

pub fn logf(x: f32) -> f32 {
    unsafe { log(x as f64) as f32 }
}

pub fn powf(x: f32, y: f64) -> f32 {
    unsafe { pow(x as f64, y) as f32 }
}

pub fn atan(y: f32, x: f32) -> f64 {
    unsafe { atan2(y as f64, x as f64) }
}

/// Rounds halves to the even number.
pub fn round(x: f64) -> i32 {
    x.round_ties_even() as i32
}

/// 0..1 with a soft start and end.
pub fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}
