//! The light of a glowing seek bar. It follows the light bar of the Cone player, a WebGL
//! shader, formula by formula: the light is added to the picture below it instead of
//! covering it, which is what makes it look like light and not like paint.
//!
//! `Lamp` works the light out for one moment, coarsely where it is smooth, which takes
//! well under a millisecond or two; the picture is kept while nothing changes. The flames
//! are worked out once per colour, as a loop.
use super::bar_scene::Shine;
use gpui_kit::RenderImage;
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    /// the flames behind the handle, and the low ones further back, which repeat
    Flames,
    Embers,
    /// a soft spot, for `bar_touch`
    Glow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Key {
    pub kind: Kind,
    pub colors: [u32; 3],
}

/// How far the flames reach, after how many px the embers repeat, and what a picture
/// has beyond that, so its edge is never the seam.
pub(crate) const FLAMES: u32 = 192;
pub(crate) const EMBERS: u32 = 128;
pub(crate) const SPARE: u32 = 4;
/// The picture of a spot shows it to this many times its reach.
pub(crate) const GLOW_OVER: f32 = 1.4;

impl Kind {
    /// Size in px (at normal size), the number of pictures and how long they last
    /// together in seconds.
    pub(crate) const fn loop_of(self) -> (u32, u32, usize, f64) {
        match self {
            Kind::Flames => (FLAMES + SPARE, 56, 24, 1.7),
            Kind::Embers => (EMBERS + 2 * SPARE, 28, 24, 1.7),
            Kind::Glow => (96, 48, 1, 1.0),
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

/// Noise along a line, another one for every `pass`.
pub(crate) fn waver(at: f32, pass: f32) -> f32 {
    noise(at, pass, 997, 991)
}

fn clouds(x: f32, y: f32, wx: i32, wy: i32) -> f32 {
    noise(x, y, wx, wy) * 0.55 + noise(x * 2.0, y * 2.0, wx * 2, wy * 2) * 0.3 + noise(x * 4.0, y * 4.0, wx * 4, wy * 4) * 0.15
}

fn bake(key: Key) -> Vec<image::Frame> {
    let (w, h, n, _) = key.kind.loop_of();
    let colors = key.colors.map(channels);
    (0..n)
        .map(|i| {
            let turn = i as f32 / n as f32;
            let picture = image::RgbaImage::from_fn(w, h, |px, py| {
                let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
                let (rgb, a) = match key.kind {
                    Kind::Flames => fire(w as f32 - x, h as f32 - y, turn, colors),
                    Kind::Embers => fire(w as f32 - x + (FLAMES - SPARE) as f32, h as f32 - y, turn, colors),
                    Kind::Glow => glow((x / w as f32 * 2.0 - 1.0) * GLOW_OVER, (y / h as f32 * 2.0 - 1.0) * GLOW_OVER, colors[0]),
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

/// A soft spot of light, `x` and `y` in parts of its reach.
fn glow(x: f32, y: f32, color: [f32; 3]) -> ([f32; 3], f32) {
    let lit = mix3(color, [1.0; 3], 0.4).map(|v| v * (-(x * x + y * y) * 3.4).exp());
    let most = lit[0].max(lit[1]).max(lit[2]).max(0.001);
    let strong = 1.0 - (-most * 1.35).exp();
    // bright light turns a little white, but keeps most of its colour
    let light: [f32; 3] = std::array::from_fn(|i| (1.0 - (-lit[i] * 1.35).exp()) * 0.35 + lit[i] / most * strong * 0.65);
    if ADDS { (light, strong * 0.3) } else { (light.map(|v| v / strong.max(0.001)), strong) }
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

// ---- the light -----------------------------------------------------------------

/// Whether the renderer can add a picture's light to what is below (the Windows one,
/// see vendor/gpui-pre-windows/PATCHES.md). Others lay it over.
pub(crate) const ADDS: bool = cfg!(windows);

/// What a bar's light does under the pointer and after a seek (see `bar_touch`), in px
/// at normal size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Touches {
    /// seeks: where, and how far each has run (0 to 1, then it is over)
    pub rings: [(f32, f32); 3],
    /// the sweep of a new video, and the spot under the pointer: where, and how strong
    pub sweep: (f32, f32),
    pub grip: (f32, f32),
}

impl Default for Touches {
    fn default() -> Self {
        Touches { rings: [(0.0, 1.0); 3], sweep: (0.0, 0.0), grip: (0.0, 0.0) }
    }
}

impl Touches {
    /// The spots along the bar: where, how far to the left and right, how strong.
    pub(crate) fn spots(&self, w: f32) -> impl Iterator<Item = (f32, f32, f32, f32)> {
        let rings = self.rings.into_iter().filter(|r| r.1 < 1.0).flat_map(move |(x, age)| {
            let run = (1.0 - (1.0 - age).powi(3)) * 210.0;
            let strength = (1.0 - age) * (1.0 - age) * 1.5;
            [((x + run).min(w), 64.0, 26.0, strength), ((x - run).max(0.0), 26.0, 64.0, strength)]
        });
        rings.chain([(self.sweep.0, 150.0, 40.0, self.sweep.1)]).filter(|s| s.3 > 0.005)
    }

    fn any(&self) -> bool {
        self.rings.iter().any(|r| r.1 < 1.0) || self.sweep.1 > 0.005 || self.grip.1 > 0.005
    }
}

/// A soft spot `x` px from its middle, reaching `left` and `right` px.
fn spot(x: f32, left: f32, right: f32) -> f32 {
    let x = x / if x < 0.0 { left } else { right };
    (-x * x * 3.4).exp()
}

/// A glowing bar at one moment, in px at normal size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Lamp {
    pub shine: Shine,
    /// where the played part ends, and the whole bar's width
    pub x: f32,
    pub w: f32,
    /// half the bar's height
    pub half: f32,
    pub time: f32,
    pub power: f32,
    pub length: f32,
    pub moving: bool,
    /// the bar runs from edge to edge of its window, so it has no start to be seen
    pub open: bool,
    /// how high the wave goes; under a scene, how far the light stays full
    pub wave: f32,
    /// from the end of the played part to the start of the bar
    pub colors: [u32; 3],
    /// how far the trail's light is out, 0 while it is dragged
    pub bloom: f32,
    pub touch: Touches,
}

/// A piece of the light from `from` to `to`, in columns of `step` px, with one more
/// column on each side.
pub(crate) struct Piece {
    pub from: f32,
    pub to: f32,
    pub step: f32,
    pub picture: Arc<RenderImage>,
}

/// What a column of the light has in common.
struct Column {
    /// behind the end of the played part, and past either end of it
    d: f32,
    past: f32,
    color: [f32; 3],
    /// light that follows the shape of the shine, and how wide it spreads
    strength: f32,
    spread: f32,
    start: f32,
    wave: f32,
    /// the spots of a touch: along the bar, under the pointer, and the flashes where a
    /// seek began (how far away, how strong, how wide)
    along: f32,
    grip: f32,
    flashes: [(f32, f32, f32); 3],
}

type Rgb = [f32; 3];

fn add(to: &mut Rgb, color: Rgb, by: f32) {
    for i in 0..3 {
        to[i] += color[i] * by;
    }
}

/// `t` from 0 at the start of the bar to 1 at the end of the played part.
pub(crate) fn along([head, mid, tail]: [Rgb; 3], t: f32) -> Rgb {
    if t < 0.5 { mix3(tail, mid, t * 2.0) } else { mix3(mid, head, t * 2.0 - 1.0) }
}

/// Round and round through three colours.
pub(crate) fn round([a, b, c]: [Rgb; 3], t: f32) -> Rgb {
    let t = t.rem_euclid(1.0) * 3.0;
    let s = smooth(0.0, 1.0, t.fract());
    match t as u32 {
        0 => mix3(a, b, s),
        1 => mix3(b, c, s),
        _ => mix3(c, a, s),
    }
}

impl Lamp {
    /// How far the light goes up and down.
    pub(crate) fn reach(&self) -> (u32, u32) {
        match self.shine {
            Shine::Trail => (78, 42),
            Shine::Flow => (44, 40),
            Shine::Neon => (70, 46),
            Shine::Wave => (30, 30),
            Shine::Fire => (62, 26),
            Shine::Under => (40, 34),
        }
    }

    fn colors(&self) -> [Rgb; 3] {
        self.colors.map(channels)
    }

    fn flowing(&self, d: f32, y: f32) -> f32 {
        if self.moving { clouds((d - self.time * 46.0) / 64.0, y / 30.0 + self.time * 0.13, 997, 991) } else { 0.5 }
    }

    fn column(&self, at: f32) -> Column {
        let colors = self.colors();
        let d = self.x - at;
        let behind = d.max(0.0);
        // a bar that runs off the window's edge has no light round its start
        let start = if self.open { at + 100.0 } else { at };
        let mut c = Column {
            d,
            past: (-start).max(-d).max(0.0),
            color: along(colors, (at / self.x.max(1.0)).clamp(0.0, 1.0)),
            strength: 0.0,
            spread: 1.0,
            start: smooth(-5.0, 7.0, start),
            wave: 0.0,
            along: self.touch.spots(self.w).map(|(x, left, right, strength)| strength * spot(at - x, left, right)).sum(),
            grip: self.touch.grip.1 * spot(at - self.touch.grip.0, 42.0, 42.0),
            flashes: self.touch.rings.map(|(x, age)| {
                let left = (1.0 - age).max(0.0).powi(2);
                (at - x, left * left * 1.1, 7.0 + 26.0 * age)
            }),
        };
        match self.shine {
            Shine::Trail => {
                c.spread = 2.2 + self.half * 0.7 + 25.0 * (1.0 - (-behind / (66.0 * self.length)).exp());
                c.strength = smooth(-3.0, 24.0, d) * (-behind / (92.0 * self.length)).exp() * 1.25 * smooth(-6.0, 80.0, start);
            }
            Shine::Flow => c.color = round(colors, at / self.w.max(1.0) * 1.6 - self.time * 0.055),
            Shine::Neon | Shine::Under => {}
            Shine::Wave => {
                c.wave = self.wave_at(at);
                c.strength = smooth(-5.0, 3.0, d) * c.start;
            }
            Shine::Fire => {
                c.color = mix3(colors[2], colors[1], 0.6);
                let flicker = if self.moving { 0.8 + 0.4 * noise(self.time * 5.0, 1.0, 997, 991) } else { 1.0 };
                c.strength = smooth(-20.0, 20.0, d) * c.start * flicker;
            }
        }
        c
    }

    /// The wave's line at `at`.
    pub(crate) fn wave_at(&self, at: f32) -> f32 {
        self.wave * smooth(0.0, 18.0, self.x - at) * smooth(0.0, 18.0, at) * (at / 7.2 - self.time * 3.4).sin()
    }

    /// The light of a column `y` px below the middle of the bar.
    fn light(&self, c: &Column, y: f32) -> Rgb {
        let far = y.abs();
        let head = channels(self.colors[0]);
        let white = [1.0; 3];
        let played = c.past.hypot(far);
        let mut lit = [0.0; 3];
        match self.shine {
            Shine::Trail => {
                if c.strength > 0.002 {
                    let across = 0.62 * (-(far / c.spread).powi(2)).exp() + 0.38 * (-far / (c.spread * 1.05)).exp();
                    let cone = across * c.strength * (1.0 + (self.flowing(c.d, y) - 0.5) * 1.1) * (0.35 + 0.65 * self.bloom);
                    add(&mut lit, c.color, cone * 1.18);
                    add(&mut lit, mix3(head, white, 0.35), cone * (-far / (self.half + 4.0)).exp() * 0.55);
                }
                add(&mut lit, c.color, (-played / (self.half + 3.0)).exp() * c.start * 0.10);
                let r = (if c.d > 0.0 { c.d * 0.45 } else { c.d * 1.15 }).hypot(y * 1.05);
                if r < 90.0 {
                    add(&mut lit, mix3(head, white, 0.62), ((-r / 5.5).exp() * 1.15 + (-r / 17.0).exp() * 0.34) * 0.82 * (0.72 + 0.28 * self.bloom));
                }
            }
            Shine::Flow => {
                add(&mut lit, c.color, (-played / (self.half * 1.1 + 3.5)).exp() * (0.42 + 0.16 * self.flowing(c.d, y)));
                add(&mut lit, mix3(c.color, white, 0.4), (-c.d.hypot(y) / 8.0).exp() * 0.7);
            }
            Shine::Neon => {
                let live = if self.moving { 1.0 + 0.05 * (self.time * 2.1).sin() + (self.flowing(c.d, y) - 0.5) * 0.22 } else { 1.0 };
                add(&mut lit, c.color, ((-played / (self.half * 0.8 + 3.2)).exp() * 0.95 + (-played / 17.0).exp() * 0.30) * live);
                add(&mut lit, mix3(head, white, 0.5), (-c.d.hypot(y) / 7.0).exp() * 0.6);
            }
            Shine::Under => add(&mut lit, c.color, (-(played - self.wave).max(0.0) / (self.half * 0.9 + 4.0)).exp() * 0.5),
            Shine::Wave => add(&mut lit, c.color, (-(y - c.wave).abs() / 5.0).exp() * 0.32 * c.strength),
            Shine::Fire => {
                let up = self.half * 0.6 - y;
                add(&mut lit, c.color, if up > 0.0 { (-up / 20.0).exp() } else { (up / 6.0).exp() } * 0.30 * c.strength);
            }
        }
        lit
    }

    /// How much light a touch adds at `y`.
    fn touched(&self, c: &Column, y: f32) -> f32 {
        let tall = self.half + 11.0;
        let mut lit = c.along * (-(y / tall).powi(2) * 3.4).exp() + c.grip * (-(y / (tall + 2.0)).powi(2) * 3.4).exp();
        for (away, strength, wide) in c.flashes {
            if strength > 0.002 {
                lit += strength * (-away.hypot(y * 1.2) / wide).exp();
            }
        }
        lit
    }

    /// How much of the pixel at `y` the played part covers, 0 to 1.
    fn covers(&self, c: &Column, y: f32) -> f32 {
        let (y, half) = if self.shine == Shine::Wave { (y - c.wave, self.half.min(2.6)) } else { (y, self.half) };
        let at = self.x - c.d;
        // a box with round ends, but for one that runs off the edge
        let from = if self.open { -100.0 } else { 0.0 };
        if self.x <= from + 0.3 {
            return 0.0;
        }
        let across = ((at - (from + self.x) / 2.0).abs() - (self.x - from) / 2.0 + half).max(0.0);
        smooth(0.75, -0.75, across.hypot(y) - half)
    }

    /// The light at `y` as a pixel: its colour, already as strong as it is, and how much
    /// it hides of what is below.
    fn pixel(&self, c: &Column, y: f32, (up, down): (u32, u32)) -> [f32; 4] {
        // nothing ends in a line where the picture does
        let edge = smooth(up as f32, up as f32 - 30.0, -y) * smooth(down as f32, down as f32 - 20.0, y) * smooth(-38.0, -18.0, self.x - c.d) * self.power;
        let ahead = smooth(-46.0, -26.0, c.d);
        let mut lit = if ahead > 0.0 { self.light(c, y).map(|v| v * edge * ahead) } else { [0.0; 3] };
        let touched = self.touched(c, y);
        if touched > 0.002 {
            add(&mut lit, mix3(channels(self.colors[0]), [1.0; 3], 0.4), touched * edge);
        }
        let most = lit.into_iter().fold(0.0, f32::max);
        if most < 0.002 {
            return [0.0; 4];
        }
        // hot parts go white, but keep some colour
        let full = 1.0 - (-most * 1.35).exp();
        let l = lit.map(|v| (1.0 - (-v * 1.35).exp()) * 0.35 + v / most * full * 0.65);
        // over the bar itself it is weaker, and a touch turns the bar white
        let bar = if self.shine == Shine::Under { 0.0 } else { self.covers(c, y) };
        let white = (touched * 0.7).clamp(0.0, 0.8) * bar;
        let hides = l.into_iter().fold(0.0, f32::max) * 0.30 * (1.0 - bar * 0.5);
        let [r, g, b] = l.map(|v| v * (1.0 - bar * 0.4) + white * (1.0 - hides));
        [r, g, b, 1.0 - (1.0 - white) * (1.0 - hides)]
    }

    /// From where to where in columns of what width.
    fn cuts(&self) -> Vec<(f32, f32, f32)> {
        const END: f32 = 40.0;
        // the wave's light has to follow the wave
        let (middle, rest) = if self.shine == Shine::Wave || self.touch.any() { (4.0, 4.0) } else { (4.0, 8.0) };
        let mut all = Vec::new();
        // a touch may shine further on than the bar's own light
        let mut to = self.x + 46.0;
        for (x, _, right, _) in self.touch.spots(self.w) {
            to = to.max(x + right * 1.5);
        }
        for (x, age) in self.touch.rings {
            if age < 1.0 {
                to = to.max(x + (7.0 + 26.0 * age) * 5.0);
            }
        }
        if self.touch.grip.1 > 0.005 {
            to = to.max(self.touch.grip.0 + 63.0);
        }
        let front = ((to.min(self.w + 40.0) - self.x - 46.0) / 4.0).ceil().max(0.0);
        let mut at = self.x + 46.0 + front * 4.0;
        let mut cut = |n: f32, step: f32| {
            if n >= 1.0 {
                all.push((at - n * step, at, step));
                at -= n * step;
            }
            at
        };
        cut(front, 4.0);
        cut(17.0, 2.0);
        // the round end of the bar is seen pixel by pixel
        cut(20.0, 1.0);
        let left = cut(8.0, 2.0);
        let left = if left > END { cut(((left - END) / middle).floor().min(108.0), middle) } else { left };
        let left = if left > END { cut(((left - END) / rest).floor(), rest) } else { left };
        cut(((left + END) / 2.0).ceil(), 2.0);
        all
    }

    /// The light in a few pictures side by side.
    pub(crate) fn pieces(&self) -> Vec<Piece> {
        let reach = self.reach();
        let rows = (reach.0 + reach.1) as usize;
        // rows away from the bar are worked out every 3 px, the ones between are blended
        let mut lines: Vec<f32> = Vec::new();
        let mut y = 0.5 - reach.0 as f32;
        while y < reach.1 as f32 {
            lines.push(y);
            y += if y.abs() < 10.0 || y + 3.0 > -10.0 && y < 0.0 { 1.0 } else { 3.0 };
        }
        lines.push(reach.1 as f32 + 3.0);
        let mut seed = 0i32;
        self.cuts().into_iter().map(|(from, to, step)| {
            let n = ((to - from) / step).round() as usize + 2;
            let mut picture = image::RgbaImage::new(n as u32, rows as u32);
            let mut line = vec![[0.0f32; 4]; lines.len()];
            for i in 0..n {
                let column = self.column(from + (i as f32 - 0.5) * step);
                for (v, y) in line.iter_mut().zip(&lines) {
                    *v = self.pixel(&column, *y, reach);
                }
                let mut k = 0;
                for row in 0..rows {
                    let y = row as f32 + 0.5 - reach.0 as f32;
                    while lines[k + 1] <= y {
                        k += 1;
                    }
                    let t = (y - lines[k]) / (lines[k + 1] - lines[k]);
                    let mut v: [f32; 4] = std::array::from_fn(|c| line[k][c] + (line[k + 1][c] - line[k][c]) * t);
                    if v[3] <= 0.0 {
                        continue;
                    }
                    if !ADDS {
                        let most = v[0].max(v[1]).max(v[2]);
                        v = [v[0] / most, v[1] / most, v[2] / most, most];
                    }
                    seed = seed.wrapping_add(1);
                    // a little noise, or the faint end shows its steps
                    let grain = hash(seed) - 0.5;
                    let [r, g, b, a] = v.map(|v| (v * 255.0 + grain).round().clamp(0.0, 255.0) as u8);
                    picture.put_pixel(i as u32, row as u32, image::Rgba([b, g, r, a]));
                }
            }
            Piece { from, to, step, picture: Arc::new(RenderImage::new(vec![image::Frame::new(picture)])) }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(shine: Shine) -> Lamp {
        Lamp { shine, x: 700.0, w: 1200.0, half: 2.5, time: 12.6, power: 1.0, length: 1.0, moving: true, open: false, wave: 3.6, colors: [0xFF8A1F, 0xFF8A1F, 0xFF8A1F], bloom: 1.0, touch: Touches::default() }
    }

    #[test]
    fn the_flames_loop_has_no_jump() {
        let color = channels(0xFF8A1F);
        for d in [10.0, 80.0, 150.0] {
            let fire = |turn: f32| fire(d, 6.0, turn, [color; 3]).1;
            assert!((fire(0.0) - fire(1.0)).abs() < 0.001);
        }
    }

    #[test]
    fn the_light_is_strongest_behind_the_end_and_fades_out_before_its_edges() {
        for shine in [Shine::Trail, Shine::Flow, Shine::Neon, Shine::Wave, Shine::Fire] {
            let l = lamp(shine);
            let (up, down) = l.reach();
            let at = |x: f32, y: f32| l.pixel(&l.column(x), y, (up, down))[0];
            assert!(at(690.0, 4.0) > at(690.0, 26.0), "{shine:?}");
            assert!(at(690.0, 4.0) > at(740.0, 4.0), "{shine:?}");
            for x in [-20.0, 0.0, 300.0, 690.0, 740.0] {
                assert!(at(x, 0.6 - up as f32) < 0.01 && at(x, down as f32 - 0.6) < 0.01, "{shine:?} {x}");
            }
            assert!(at(745.5, 3.0) < 0.005 && at(-37.5, 3.0) < 0.005, "{shine:?}");
        }
        let l = lamp(Shine::Trail);
        let at = |x: f32| l.pixel(&l.column(x), -8.0, l.reach())[0];
        assert!(at(660.0) > at(500.0) * 2.0 && at(500.0) > at(200.0));
    }

    #[test]
    fn the_pieces_of_a_light_join_without_a_gap() {
        for x in [0.0, 3.0, 30.0, 47.5, 300.0, 1100.0, 2400.0] {
            for shine in [Shine::Trail, Shine::Wave] {
                let cuts = Lamp { x, ..lamp(shine) }.cuts();
                assert!(cuts[0].1 >= x + 40.0 && cuts.last().unwrap().0 <= -38.0, "{x}");
                assert!(cuts.windows(2).all(|c| c[0].0 == c[1].1), "{x} {cuts:?}");
                assert!(cuts.iter().map(|c| (c.1 - c.0) / c.2).sum::<f32>() < 800.0, "{x}");
            }
        }
    }

    #[test]
    fn a_touch_lights_the_place_it_is_at() {
        let still = lamp(Shine::Trail);
        // a seek to 1000 px, far beyond the end of the played part
        let hit = Lamp { touch: Touches { rings: [(1000.0, 0.1), (0.0, 1.0), (0.0, 1.0)], ..Touches::default() }, ..still };
        let at = |l: &Lamp, x: f32, y: f32| l.pixel(&l.column(x), y, l.reach())[0];
        assert!(at(&still, 1000.0, 3.0) < 0.01 && at(&hit, 1000.0, 3.0) > 0.3);
        assert!(hit.cuts()[0].1 > 1050.0 && still.cuts()[0].1 < 760.0);
        assert!(hit.cuts().windows(2).all(|c| c[0].0 == c[1].1));
        // while dragged the light draws in, and the end of the bar stays lit
        let held = Lamp { bloom: 0.0, ..still };
        assert!(at(&held, 640.0, 12.0) < at(&still, 640.0, 12.0) * 0.6);
        assert!(at(&held, 702.0, 0.0) > at(&still, 702.0, 0.0) * 0.6);
    }

    /// Writes a still light laid over grey as raw RGB, to measure against another one.
    #[test]
    #[ignore = "writes to the folder in LIGHT_OUT"]
    fn a_light_as_numbers() {
        let out = std::path::PathBuf::from(std::env::var("LIGHT_OUT").unwrap());
        let touch = Touches { rings: [(671.0, 0.2), (0.0, 1.0), (0.0, 1.0)], ..Touches::default() };
        for (name, x, half, touch) in [("rest", 498.0, 2.5, Touches::default()), ("click", 671.0, 3.75, touch)] {
            let l = Lamp { x, w: 1032.0, half, power: 0.8, moving: false, colors: [0x2DD4BF, 0x38A3FF, 0x6D7BFF], touch, ..lamp(Shine::Trail) };
            let (up, down) = l.reach();
            let mut all = Vec::new();
            for y in 0..up + down {
                for x in 0..1032 {
                    let [r, g, b, a] = l.pixel(&l.column(x as f32 + 0.5), y as f32 + 0.5 - up as f32, (up, down));
                    all.extend([r, g, b].map(|v| ((v + 0.25 * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8));
                }
            }
            std::fs::write(out.join(format!("{name}.rgb")), all).unwrap();
        }
    }

    #[test]
    fn a_light_is_worked_out_quickly() {
        for shine in [Shine::Trail, Shine::Flow, Shine::Neon, Shine::Wave, Shine::Fire] {
            let start = Instant::now();
            for i in 0..20 {
                Lamp { time: i as f32 / 30.0, ..lamp(shine) }.pieces();
            }
            println!("LIGHT {shine:?}: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
        }
    }

    #[test]
    fn lights_no_longer_drawn_are_given_back() {
        let keys: Vec<Key> = (0..3).map(|i| Key { kind: Kind::Embers, colors: [i; 3] }).collect();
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
