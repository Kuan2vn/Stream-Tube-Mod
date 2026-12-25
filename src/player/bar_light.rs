//! The two things a glowing seek bar can't get from plain quads and shadows: the smoky
//! cone of light behind the handle, and fire. Both are worked out once per colour on a
//! thread of their own, as a short loop of small pictures that then only slide along
//! with the bar. The formulas follow the light bar of the Cone player (a WebGL shader).
use gpui_kit::RenderImage;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Cone,
    /// the flames behind the handle, and the low ones further back, which repeat
    Flames,
    Embers,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Key {
    pub kind: Kind,
    pub colors: [u32; 3],
    /// strength of the light in percent
    pub power: u32,
}

/// How far the flames reach, after how many px the embers repeat, and what a picture
/// has beyond that, so its edge is never the seam.
pub(crate) const FLAMES: u32 = 192;
pub(crate) const EMBERS: u32 = 128;
pub(crate) const SPARE: u32 = 4;

impl Kind {
    /// Size on the screen in px (at normal size), how much larger than the picture that
    /// is, the number of pictures and how long they last together in seconds.
    pub(crate) const fn loop_of(self) -> (u32, u32, u32, usize, f64) {
        match self {
            // smooth, so half the size is enough
            Kind::Cone => (340, 96, 2, 16, 5.6),
            Kind::Flames => (FLAMES + SPARE, 56, 1, 24, 1.7),
            Kind::Embers => (EMBERS + 2 * SPARE, 28, 1, 24, 1.7),
        }
    }
}

struct Entry {
    key: Key,
    picture: Option<Arc<RenderImage>>,
    used: Instant,
}

static LIGHTS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
/// More than this (about 1 MB each) are only kept while they are on screen.
const KEEP: usize = 4;

/// The pictures for `key`, None until they are ready.
pub(crate) fn light(key: Key) -> Option<Arc<RenderImage>> {
    let mut all = LIGHTS.lock();
    if let Some(e) = all.iter_mut().find(|e| e.key == key) {
        e.used = Instant::now();
        return e.picture.clone();
    }
    all.push(Entry { key, picture: None, used: Instant::now() });
    drop(all);
    std::thread::spawn(move || {
        let picture = Arc::new(RenderImage::new(bake(key)));
        if let Some(e) = LIGHTS.lock().iter_mut().find(|e| e.key == key) {
            e.picture = Some(picture);
        }
    });
    None
}

/// Whether some are still being worked out.
pub(crate) fn working() -> bool {
    LIGHTS.lock().iter().any(|e| e.picture.is_none())
}

/// Forgets those that were not drawn lately, but for the newest `keep`, and returns
/// their images for the caller to free.
pub(crate) fn forget(keep: usize) -> Vec<Arc<RenderImage>> {
    let mut all = LIGHTS.lock();
    let mut gone = Vec::new();
    while all.len() > keep {
        let old = |e: &Entry| e.picture.is_some() && e.used.elapsed() > Duration::from_secs(1);
        let Some(i) = (0..all.len()).filter(|&i| old(&all[i])).min_by_key(|&i| all[i].used) else { break };
        gone.extend(all.remove(i).picture);
    }
    gone
}

pub(crate) fn forget_old() -> Vec<Arc<RenderImage>> {
    forget(KEEP)
}

pub(crate) fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0)
}

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// A number from 0 to 1 that belongs to `n`.
pub(crate) fn hash(n: i32) -> f32 {
    let mut n = n as u32;
    n = (n ^ n >> 16).wrapping_mul(0x45d9_f3b).wrapping_add(0x9E37_79B9);
    n = (n ^ n >> 15).wrapping_mul(0x2c1b_3c6d);
    ((n ^ n >> 13) & 0xFFFF) as f32 / 65535.0
}

/// Soft noise that repeats every `wx` by `wy` cells.
fn noise(x: f32, y: f32, wx: i32, wy: i32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(0.0, 1.0, x - ix), smooth(0.0, 1.0, y - iy));
    let at = |dx: i32, dy: i32| hash((ix as i32 + dx).rem_euclid(wx) + (iy as i32 + dy).rem_euclid(wy) * 131 + wx * 7919);
    let (a, b) = (at(0, 0) + (at(1, 0) - at(0, 0)) * fx, at(0, 1) + (at(1, 1) - at(0, 1)) * fx);
    a + (b - a) * fy
}

fn clouds(x: f32, y: f32, wx: i32, wy: i32) -> f32 {
    noise(x, y, wx, wy) * 0.55 + noise(x * 2.0, y * 2.0, wx * 2, wy * 2) * 0.3 + noise(x * 4.0, y * 4.0, wx * 4, wy * 4) * 0.15
}

fn bake(key: Key) -> Vec<image::Frame> {
    let (w, h, large, n, _) = key.kind.loop_of();
    let (w, h, large) = (w / large, h / large, large as f32);
    let power = key.power as f32 / 100.0;
    let colors = key.colors.map(channels);
    (0..n)
        .map(|i| {
            let turn = i as f32 / n as f32;
            let picture = image::RgbaImage::from_fn(w, h, |px, py| {
                let (x, y) = ((px as f32 + 0.5) * large, (py as f32 + 0.5) * large);
                let (rgb, a) = match key.kind {
                    Kind::Cone => cone(w as f32 * large - x, (y - h as f32 * large / 2.0).abs(), turn, colors[0], power),
                    Kind::Flames => fire(w as f32 - x, h as f32 - y, turn, colors),
                    Kind::Embers => fire(w as f32 - x + (FLAMES - SPARE) as f32, h as f32 - y, turn, colors),
                };
                // a little noise, or the faint end shows its steps
                let a = a * 255.0 + (hash((px + py * 977 + i as u32 * 31) as i32) - 0.5) * if a > 0.004 { 1.0 } else { 0.0 };
                let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                // the order the renderer wants
                image::Rgba([b, g, r, a.clamp(0.0, 255.0).round() as u8])
            });
            image::Frame::new(picture)
        })
        .collect()
}

/// The light `d` px behind the handle and `ay` px off the bar, `turn` (0 to 1) through
/// the loop: its colour and how much it covers.
fn cone(d: f32, ay: f32, turn: f32, color: [f32; 3], power: f32) -> ([f32; 3], f32) {
    let white = [1.0; 3];
    let spread = 4.0 + 25.0 * (1.0 - (-d / 66.0).exp());
    let across = 0.62 * (-(ay / spread).powi(2)).exp() + 0.38 * (-ay / (spread * 1.05)).exp();
    // wisps that drift back through it
    let flow = clouds(d / 64.0 - turn * 4.0, ay / 30.0, 4, 64);
    let along = smooth(-3.0, 24.0, d) * (-d / 92.0).exp() * 1.25 * smooth(340.0, 200.0, d);
    let edge = smooth(48.0, 34.0, ay);
    let v = across * along * (1.0 + (flow - 0.5) * 2.0) * edge;
    let near = mix3(color, white, 0.35 + 0.45 * (-d / 40.0).exp());
    let lit: [f32; 3] = std::array::from_fn(|i| (color[i] * 1.18 + near[i] * (-ay / 6.5).exp() * 0.55) * v * power);
    let most = lit.into_iter().fold(0.0, f32::max);
    if most <= 0.0 {
        return (color, 0.0);
    }
    let full = 1.0 - (-most * 1.35).exp();
    // hot parts go white, but keep some colour
    let out = lit.map(|l| (1.0 - (-l * 1.35).exp()) * 0.35 + l / most * full * 0.65);
    // it adds to a dark picture, and must not paint over a bright one
    (out.map(|v| v / full.max(0.001)), full.powf(1.35) * 0.82)
}

/// Fire `up` px above the bar.
fn fire(d: f32, up: f32, turn: f32, [deep, mid, hot]: [[f32; 3]; 3]) -> ([f32; 3], f32) {
    // the embers repeat, so they don't get lower
    let tall = 11.0 + 25.0 * (-d.min(FLAMES as f32) / 70.0).exp();
    let n = clouds(d / 8.0, up / 13.0 - turn * 4.0, 16, 4) + 0.35 * noise(d / 4.0, up / 6.5 - turn * 8.0, 32, 8) - 0.17;
    let e = (1.25 * n + 0.54 - up / tall * 1.15).clamp(0.0, 1.0) * smooth(-1.0, 8.0, d);
    let color = mix3(mix3(deep, mid, smooth(0.1, 0.55, e)), hot, smooth(0.5, 0.95, e));
    (color, smooth(0.06, 0.5, e) * 0.95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_is_strongest_behind_the_handle_and_its_loop_has_no_jump() {
        let color = channels(0xFF8A1F);
        let at = |d: f32, ay: f32, turn: f32| cone(d, ay, turn, color, 1.0).1;
        assert!(at(30.0, 1.0, 0.0) > at(200.0, 1.0, 0.0) && at(30.0, 1.0, 0.0) > at(30.0, 30.0, 0.0));
        assert!(at(339.0, 0.0, 0.3) < 0.01 && at(60.0, 48.0, 0.3) < 0.01);
        for d in [10.0, 80.0, 150.0] {
            assert!((at(d, 4.0, 0.0) - at(d, 4.0, 1.0)).abs() < 0.001);
            let fire = |turn: f32| fire(d, 6.0, turn, [color; 3]).1;
            assert!((fire(0.0) - fire(1.0)).abs() < 0.001);
        }
    }

    #[test]
    fn lights_no_longer_drawn_are_given_back() {
        let keys: Vec<Key> = (0..3).map(|i| Key { kind: Kind::Embers, colors: [i; 3], power: 100 }).collect();
        for key in &keys {
            assert!(light(*key).is_none());
        }
        while working() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(keys.iter().all(|k| light(*k).is_some_and(|p| p.frame_count() == 24)));
        assert!(forget(0).is_empty(), "just drawn");
        std::thread::sleep(Duration::from_millis(1050));
        light(keys[2]);
        assert_eq!(forget(0).len(), 2);
    }
}
