//! Looks of the seek bar's played part: the plain one, and a few with a figure in
//! place of the round handle: drawings of this app's own (`assets/bar`), a picture the
//! user picks, or the memes in the `memes` folder of the data directory. None of
//! those come with the app: the pictures belong to their makers.
//!
//! What moves takes its step from the video's own clock. The player is drawn again
//! for every video frame anyway, so an animated bar costs no extra redraw, and it
//! stands still with the video.
use crate::store;
use gpui_kit::*;

use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum BarStyle {
    Classic,
    Rainbow,
    Rocket,
    Duck,
    Dachshund,
    /// A picture or GIF of the user's own
    Custom,
    /// A picture of the memes folder, by its place in `memes()`
    Meme(u16),
}

/// Setting value, style and name, in the order the settings show them.
pub(crate) const STYLES: &[(&str, BarStyle, &str)] = &[
    ("classic", BarStyle::Classic, "Classic"),
    ("rainbow", BarStyle::Rainbow, "Rainbow"),
    ("rocket", BarStyle::Rocket, "Rocket"),
    ("duck", BarStyle::Duck, "Rubber duck"),
    ("dachshund", BarStyle::Dachshund, "Long dachshund"),
    ("custom", BarStyle::Custom, "Your own GIF"),
];

pub(crate) fn current() -> BarStyle {
    let s = store::settings_snapshot();
    let key = s.progress_style.as_str();
    if let Some((_, style, _)) = STYLES.iter().find(|(k, ..)| *k == key) {
        return *style;
    }
    let name = match key {
        // two drawings of this app that the real ones replaced
        "rainbow-cat" => "Nyan Cat",
        "pop-cat" => "Pop Cat",
        _ => key.strip_prefix(MEME).unwrap_or_default(),
    };
    memes().iter().position(|m| m.name == name).map_or(BarStyle::Classic, |i| BarStyle::Meme(i as u16))
}

/// What the setting of a meme starts with, before its name.
const MEME: &str = "meme:";
/// More files than this are hardly meant.
const MEME_LIMIT: usize = 200;

pub(crate) struct Meme {
    pub name: String,
    path: PathBuf,
}

impl Meme {
    pub(crate) fn key(&self) -> String {
        format!("{MEME}{}", self.name)
    }
}

pub(crate) fn memes_dir() -> PathBuf {
    store::data_dir().join("memes")
}

/// The pictures in the memes folder, in the order of their file names. Read once, so
/// a file added later shows after a restart.
pub(crate) fn memes() -> &'static [Meme] {
    static MEMES: OnceLock<Vec<Meme>> = OnceLock::new();
    MEMES.get_or_init(|| read_memes(&memes_dir()))
}

fn read_memes(dir: &std::path::Path) -> Vec<Meme> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| {
        let kind = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        ["gif", "webp", "png", "jpg", "jpeg"].contains(&kind.as_str()) && p.is_file()
    }).collect();
    files.sort();
    let mut memes: Vec<Meme> = Vec::new();
    for path in files {
        // "01 Nyan Cat.gif": the number only sorts
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let name = stem.trim_start_matches(|c: char| c.is_ascii_digit() || " .-_".contains(c)).trim();
        let name = if name.is_empty() { stem } else { name.to_string() };
        if memes.len() < MEME_LIMIT && memes.iter().all(|m| m.name != name) {
            memes.push(Meme { name, path });
        }
    }
    memes
}

const RAINBOW: [u32; 6] = [0xFF3B30, 0xFF9500, 0xFFD60A, 0x34C759, 0x0A84FF, 0xAF52DE];
/// How tall the figures are, and how wide for that (the drawings are twice as large).
const FIGURE_H: f32 = 30.0;
/// Pictures are taller: a photo needs the room to be recognised.
const PICTURE_H: f32 = 40.0;
const PICTURE_LIFT: f32 = 6.0;

macro_rules! drawings {
    ($($name:literal),*) => {
        /// The drawing served as `bar/<name>.svg`.
        pub(crate) fn drawing(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../assets/bar/", $name, ".svg"))),)*
                _ => None,
            }
        }
        #[cfg(test)]
        const DRAWINGS: &[&str] = &[$($name),*];
    };
}
drawings!("rocket-0", "rocket-1", "duck-0", "duck-1", "dog-0", "dog-1", "tail-0", "tail-1");

/// What a bar shows right now.
#[derive(Clone, Copy)]
pub(crate) struct Bar {
    /// width and height in px
    pub w: f32,
    pub h: f32,
    /// played part, 0 to 1
    pub frac: f32,
    /// position in the video in seconds, which moves the figure
    pub time: f64,
    /// the handle is dragged
    pub held: bool,
    pub accent: Hsla,
    /// how large the figure is, 1 for normal
    pub k: f32,
    /// the picture's own colours instead of the accent
    pub tinted: bool,
    /// glow, shine and the small things that fly off the figure
    pub effects: bool,
}

// ---- colours and effects of the pictures ------------------------------------

/// What flies off a figure.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fx {
    /// a sign that rises behind it, in these colours
    Sign(&'static str, &'static [u32]),
    Confetti,
    Drops(u32),
    Bubbles(u32),
    Puffs,
    Speed,
}

const NOTES: Fx = Fx::Sign("\u{266A}", &[0xFFFFFF, 0xFF8AC4, 0x8AD8FF, 0xFFE07A]);
const STARS: Fx = Fx::Sign("\u{2726}", &[0xFFFFFF, 0xFFE07A]);
const HEARTS: Fx = Fx::Sign("\u{2665}", &[0xFF4F87, 0xFF9EC4]);
const MARKS: Fx = Fx::Sign("?", &[0xFFFFFF, 0xC9BBFF]);

/// Bars that go with well-known memes: a part of the name (the first that fits
/// counts), the colours the played part runs through, and what flies.
const THEMES: &[(&str, [u32; 2], Fx)] = &[
    ("pop cat", [0xFFB3C9, 0xFF3D73], Fx::Bubbles(0xFFB3C9)),
    ("oiia", [0x39FF88, 0xB14CFF], NOTES),
    ("happy", [0xFFC247, 0xFF4F9A], Fx::Confetti),
    ("banana cat", [0xFFF07A, 0xF5B400], Fx::Drops(0x6EC8FF)),
    ("huh", [0xD5CBFF, 0x7A66E8], MARKS),
    ("bongo", [0xFFFFFF, 0xFF8FBE], NOTES),
    ("kitten", [0xFFD6A6, 0xFF7750], NOTES),
    ("loading", [0xE4E8EE, 0x7F8DA3], Fx::Sign("\u{2022}", &[0xFFFFFF, 0xB8C2D0])),
    ("crying", [0xA8DEFF, 0x2A78E4], Fx::Drops(0x8FD3FF)),
    ("dancing doge", [0xFFDF85, 0xEC7F31], NOTES),
    ("doge", [0xFFE9A3, 0xD79A2B], STARS),
    ("cheems", [0xFFD894, 0xB4682A], STARS),
    ("toothless", [0x5566FF, 0x17E5C0], NOTES),
    ("banana", [0xFFF47A, 0xFFAE00], Fx::Confetti),
    ("pedro", [0xFF5FA2, 0x6E55FF], NOTES),
    ("coffin", [0xF8DC7C, 0x96602B], NOTES),
    ("rick", [0xFF6FB5, 0x52A8FF], HEARTS),
    ("chill", [0x9BE3D2, 0x37907F], Fx::Puffs),
    ("tung", [0xF0A35E, 0x8A4518], STARS),
    ("hamster", [0xC6CFDB, 0x5A7FB0], Fx::Drops(0x8FD3FF)),
    ("monkey", [0xE8623A, 0x35A78C], Fx::Drops(0xBFE8FF)),
    ("dat boi", [0x9CFF6B, 0x179A3C], Fx::Puffs),
    ("sonic", [0x4FC3FF, 0x1238E0], Fx::Speed),
    ("among", [0xFF6B5E, 0xB3101F], STARS),
    ("shrek", [0xCBE85A, 0x5A8D18], Fx::Bubbles(0xB6D94C)),
];

fn theme(name: &str) -> Option<([u32; 2], Fx)> {
    let name = name.to_lowercase();
    THEMES.iter().find(|(part, ..)| name.contains(part)).map(|(_, colors, fx)| (*colors, *fx))
}

/// Two shades of the colour a picture shows most (its pixels are BGRA), for memes
/// without a theme and the user's own picture. None for a grey one.
fn colors_of(bgra: &[u8]) -> Option<[u32; 2]> {
    // hues in 24 parts, vivid pixels count more
    let mut parts = [(0.0f32, [0.0f32; 3]); 24];
    for px in bgra.chunks_exact(4).filter(|px| px[3] > 200) {
        let c = Hsla::from(Rgba { r: px[2] as f32 / 255.0, g: px[1] as f32 / 255.0, b: px[0] as f32 / 255.0, a: 1.0 });
        let weight = c.s * (1.0 - (2.0 * c.l - 1.0).abs());
        if weight > 0.12 {
            let part = &mut parts[(c.h * 24.0) as usize % 24];
            part.0 += weight;
            for (sum, v) in part.1.iter_mut().zip([px[2], px[1], px[0]]) {
                *sum += v as f32 * weight;
            }
        }
    }
    let (weight, sum) = parts.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if weight < 4.0 {
        return None;
    }
    let mut c = Hsla::from(Rgba { r: sum[0] / weight / 255.0, g: sum[1] / weight / 255.0, b: sum[2] / weight / 255.0, a: 1.0 });
    c.s = c.s.max(0.6);
    let shade = |l: f32| {
        let c = Rgba::from(Hsla { l, ..c });
        [c.r, c.g, c.b].into_iter().fold(0u32, |all, v| all << 8 | (v * 255.0).round() as u32)
    };
    Some([shade(0.72), shade(0.46)])
}

/// A styled bar's parts: what lies on the bar, below its marks (sponsor segments,
/// repeat points), and what stands on top of everything.
pub(crate) struct Played {
    pub trail: Vec<AnyElement>,
    pub figure: Vec<AnyElement>,
}

impl Bar {
    fn step(&self, per_second: f64) -> usize {
        (self.time * per_second).rem_euclid(2.0) as usize
    }

    /// Up and down by `size` px, `per_second` times.
    fn bob(&self, per_second: f64, size: f32) -> f32 {
        (self.time * per_second * std::f64::consts::TAU).sin() as f32 * size
    }

    /// A strip of the bar, `h` tall and centred on it.
    fn strip(&self, left: f32, right: f32, h: f32) -> Div {
        div().absolute().left(px(left)).w(px((right - left).max(0.0))).h(px(h)).top(px((self.h - h) / 2.0))
    }

    /// The played part in two colours, with a light upper edge and, with effects on, a
    /// glow and a shine that runs along it.
    fn band(&self, x: f32, from: Hsla, to: Hsla) -> Vec<AnyElement> {
        let blend = |a, b| linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.));
        let mut band = self.strip(0.0, x, self.h).bg(blend(from, to));
        if self.effects {
            band = band.shadow(vec![BoxShadow { color: to.opacity(0.55), offset: point(px(0.), px(0.)), blur_radius: px(5.0 + self.h * 0.6), spread_radius: px(0.5), inset: false }]);
        }
        let mut all = vec![band.into_any_element()];
        if self.h >= 4.0 {
            all.push(self.strip(0.0, x, self.h).child(div().w_full().h(relative(0.4)).bg(hsla(0., 0., 1., 0.22))).into_any_element());
        }
        if self.effects {
            // passes every 4 s, whatever the bar's length
            const SHINE: f32 = 70.0;
            let at = (self.time / 4.0).rem_euclid(1.0) as f32 * (x + SHINE * 2.0) - SHINE;
            let (clear, light) = (hsla(0., 0., 1., 0.0), hsla(0., 0., 1., 0.6));
            for (a, b, from, to) in [(at - SHINE / 2.0, at, clear, light), (at, at + SHINE / 2.0, light, clear)] {
                if a >= 0.0 && b <= x {
                    all.push(self.strip(a, b, self.h).bg(blend(from, to)).into_any_element());
                }
            }
        }
        all
    }

    /// What flies off a figure `w` by `h` px whose centre is `lift` px above the bar at `x`.
    fn flying(&self, fx: Fx, x: f32, w: f32, h: f32, lift: f32) -> Vec<AnyElement> {
        const N: usize = 6;
        let k = self.k;
        let middle = self.h / 2.0 - lift;
        let mut all = Vec::new();
        for i in 0..N {
            // each on its own course, evenly spread in time
            let own = (i as f32 * 0.618).fract();
            let pace = if fx == Fx::Speed { 1.6 } else { 0.5 };
            let age = (self.time * pace + i as f64 / N as f64).rem_euclid(1.0) as f32;
            let alpha = (1.0 - age) * (age * 8.0).min(1.0);
            let back = x - w * 0.35 - (6.0 + age * 46.0 + own * 14.0) * k;
            let rise = middle - h * 0.1 - (age * 20.0 + own * 10.0) * k;
            let dot = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x - w / 2.0)).top(px(y - h / 2.0)).w(px(w)).h(px(h));
            let (at, piece) = match fx {
                Fx::Sign(sign, colors) => {
                    let size = (10.0 + own * 5.0) * k;
                    let sway = ((age + own) * 9.0).sin() * 2.5 * k;
                    let color = Hsla::from(rgb(colors[i % colors.len()])).opacity(alpha);
                    (back, dot(back, rise + sway, size * 1.6, size * 1.2).flex().items_center().justify_center().text_size(px(size)).line_height(px(size * 1.2)).text_color(color).child(sign))
                }
                Fx::Confetti => {
                    let turn = ((self.time * 6.0) as f32 + i as f32).cos().abs().max(0.2);
                    let color = Hsla::from(rgb(RAINBOW[i % RAINBOW.len()])).opacity(alpha);
                    (back, dot(back, rise, 5.0 * k, 5.0 * k * turn).bg(color))
                }
                Fx::Drops(color) => {
                    // from the face down past the bar, faster and faster
                    let at = x + (own - 0.5) * w * 0.9;
                    let color = Hsla::from(rgb(color)).opacity((1.0 - age * age) * (age * 8.0).min(1.0));
                    (at, dot(at, middle - h * 0.15 + age * age * h * 0.75, 3.0 * k, 5.0 * k).rounded_full().bg(color))
                }
                Fx::Bubbles(color) => {
                    let size = (4.0 + age * 6.0) * k;
                    let color = Hsla::from(rgb(color));
                    (back, dot(back, rise, size, size).rounded_full().border_1().border_color(color.opacity(alpha)).bg(color.opacity(alpha * 0.3)))
                }
                Fx::Puffs => {
                    let size = (4.0 + age * 7.0) * k;
                    (back, dot(back, self.h / 2.0 - (own * 6.0 + age * 5.0) * k, size, size).rounded_full().bg(hsla(0., 0., 1., alpha * 0.5)))
                }
                Fx::Speed => {
                    let y = middle + (i as f32 / (N - 1) as f32 - 0.5) * h * 0.7;
                    let color = Hsla::from(rgb([0xFFFFFF, 0x8FD8FF][i % 2])).opacity(alpha * 0.9);
                    (back - 8.0 * k, dot(back, y, 20.0 * k, 1.5 * k).rounded_full().bg(color))
                }
            };
            if at > 4.0 && alpha > 0.02 {
                all.push(piece.into_any_element());
            }
        }
        all
    }

    /// Nyan Cat's ribbon up to `x`: pieces that step up and down by turns.
    fn ribbon(&self, x: f32, lift: f32) -> AnyElement {
        const PIECE: f32 = 14.0;
        let stripe = 3.0 * self.k;
        let wave = 1.5 * self.k;
        let flap = self.step(5.0);
        self.strip(0.0, x, stripe * 6.0 + wave).mt(px(-lift)).child(canvas(|_, _, _| {}, move |b, _, window, _| {
            let w = f32::from(b.size.width);
            for i in 0..(w / PIECE).ceil() as usize {
                // counted from the cat, so the ribbon follows it instead of flickering
                let right = w - i as f32 * PIECE;
                let left = (right - PIECE).max(0.0);
                let up = if (i + flap) % 2 == 0 { 0.0 } else { wave };
                for (n, color) in RAINBOW.into_iter().enumerate() {
                    let at = Bounds::new(point(b.origin.x + px(left), b.origin.y + px(up + n as f32 * stripe)), size(px(right - left), px(stripe)));
                    window.paint_quad(fill(at, rgb(color)));
                }
            }
        }).size_full()).into_any_element()
    }

    /// A drawing with its centre at `x`, `lift` px above the bar's (both sizes for `k` = 1).
    fn figure(&self, name: &str, step: usize, x: f32, w: f32, lift: f32) -> AnyElement {
        img(SharedString::from(format!("bar/{name}-{step}.svg")))
            .absolute()
            .left(px(x - w * self.k / 2.0))
            .top(px((self.h - FIGURE_H * self.k) / 2.0 - lift * self.k))
            .w(px(w * self.k))
            .h(px(FIGURE_H * self.k))
            .into_any_element()
    }
}

/// How far a picture's centre is above the bar: its feet stay above the buttons
/// below, however large it is.
fn picture_lift(k: f32) -> f32 {
    (PICTURE_H * k / 2.0 - 14.0).max(PICTURE_LIFT * k)
}

/// How far a figure of size `k` reaches above the bar (what floats over the handle keeps clear).
pub(crate) fn reach(style: BarStyle, k: f32) -> f32 {
    match style {
        BarStyle::Classic | BarStyle::Rainbow => 0.0,
        BarStyle::Duck => 25.0 * k,
        BarStyle::Custom | BarStyle::Meme(_) => PICTURE_H * k / 2.0 + picture_lift(k),
        BarStyle::Dachshund => 18.0 * k + (k - 1.0).max(0.0) * 10.0,
        _ => 18.0 * k,
    }
}

/// The bar's height with the pointer on it, `percent` of normal: a little more under
/// a picture, so its colours show.
pub(crate) fn thickness(style: BarStyle, percent: f32) -> f32 {
    percent / 100.0 * if matches!(style, BarStyle::Custom | BarStyle::Meme(_)) { 7.0 } else { 5.0 }
}

/// Whether the style draws its own handle.
pub(crate) fn has_figure(style: BarStyle) -> bool {
    reach(style, 1.0) > 0.0
}

/// The played part of the bar in this style, None for the plain one (or a picture
/// that isn't there). Everything is placed inside the bar's own box.
pub(crate) fn played(style: BarStyle, bar: Bar) -> Option<Played> {
    if bar.w < 1.0 {
        return None;
    }
    let x = bar.w * bar.frac.clamp(0.0, 1.0);
    let k = bar.k;
    let (trail, figure) = match style {
        BarStyle::Classic => return None,
        BarStyle::Rainbow => {
            // flows slowly along the bar
            let flow = (bar.time * 0.08).rem_euclid(1.0) as f32;
            let h = bar.h;
            (vec![bar.strip(0.0, x, h).child(canvas(|_, _, _| {}, move |b, _, window, _| {
                let n = ((x / 60.0).ceil() as usize).clamp(1, 40);
                let hue = |i: usize| hsla((i as f32 * 60.0 / 900.0 - flow).rem_euclid(1.0), 0.95, 0.58, 1.0);
                for i in 0..n {
                    let w = b.size.width / n as f32;
                    let at = Bounds::new(point(b.origin.x + w * i as f32, b.origin.y), size(w + px(0.5), b.size.height));
                    window.paint_quad(fill(at, linear_gradient(90., linear_color_stop(hue(i), 0.), linear_color_stop(hue(i + 1), 1.))));
                }
            }).size_full()).into_any_element()], vec![])
        }
        BarStyle::Rocket => {
            let mid = x * 0.6;
            let (cold, warm, hot) = (rgb(0x5B2BE0), rgb(0xE5304A), rgb(0xFF9F2E));
            let blend = |a, b| linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.));
            let mut trail = vec![
                bar.strip(0.0, mid, bar.h).bg(blend(cold, warm)).into_any_element(),
                bar.strip(mid, x, bar.h).bg(blend(warm, hot)).into_any_element(),
            ];
            // puffs of smoke that stay behind
            for i in 0..3 {
                let age = (bar.time * 0.9 + i as f64 / 3.0).rem_euclid(1.0) as f32;
                let (at, r) = (x - (24.0 + age * 40.0) * k, (2.0 + age * 3.5) * k);
                if at > r && bar.effects {
                    trail.push(bar.strip(at - r, at + r, r * 2.0).rounded_full().bg(hsla(0., 0., 1., 0.55 * (1.0 - age))).into_any_element());
                }
            }
            (trail, vec![bar.figure("rocket", bar.step(9.0), x, 45.0, bar.bob(2.0, 0.7))])
        }
        BarStyle::Duck => {
            let phase = bar.time as f32 * 5.0;
            let water = |from: f32| bar.strip(from.max(0.0), x, 11.0 * k).child(canvas(|_, _, _| {}, move |b, _, window, _| {
                let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
                let wave = |color: Hsla, top: f32, shift: f32, window: &mut Window| {
                    let mut path = PathBuilder::fill();
                    path.move_to(point(px(x0), px(y0 + h)));
                    let n = (w / 5.0).ceil().max(1.0) as usize;
                    for i in 0..=n {
                        let at = w * i as f32 / n as f32;
                        path.line_to(point(px(x0 + at), px(y0 + (top + ((w - at) * 0.24 / k + phase + shift).sin() * 1.3) * k)));
                    }
                    path.line_to(point(px(x0 + w), px(y0 + h)));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                };
                if w > 1.0 {
                    wave(rgb(0x7CC8FF).into(), 1.6, 1.6, window);
                    wave(rgb(0x1E88E5).into(), 3.4, 0.0, window);
                }
            }).size_full()).into_any_element();
            // the duck sits in it: the waves run on in front of it
            let duck = bar.figure("duck", bar.step(1.6), x - 12.0 * k, 34.0, 10.0 + bar.bob(0.8, 1.0));
            (vec![water(0.0)], vec![duck, water(x - 32.0 * k)])
        }
        BarStyle::Dachshund => {
            // the longer the video has played, the longer the dog
            let (front, back) = (36.0 * k, 18.0 * k);
            let head = x.max(back + front / 2.0 - 2.0);
            let (from, to) = (back - 1.5, head - front / 2.0 + 1.5);
            let step = bar.step(6.0);
            // a large one stands higher, clear of the buttons
            let hop = 3.0 + bar.bob(3.0, 0.5) + (1.0 - 1.0 / k).max(0.0) * 10.0;
            // the back's line in the drawings runs from 28 to 50 of 64
            let at = |y: f32| (bar.h - FIGURE_H * k) / 2.0 - hop * k + y * FIGURE_H * k / 64.0;
            let band = |a: f32, b: f32, color: u32| div().absolute().left(px(from)).w(px((to - from).max(0.0))).top(px(at(a))).h(px((b - a) * FIGURE_H * k / 64.0)).bg(rgb(color)).into_any_element();
            (
                vec![band(26.7, 51.3, 0x2B1B12), band(29.3, 48.7, 0xA9662F), band(44.0, 48.0, 0xD9985A)],
                vec![bar.figure("tail", step, back / 2.0, 18.0, hop), bar.figure("dog", step, head, 36.0, hop)],
            )
        }
        BarStyle::Custom | BarStyle::Meme(_) => {
            let (picture, w, own) = picture_at(style, bar.time)?;
            let (w, h) = (w * k, PICTURE_H * k);
            let name = if let BarStyle::Meme(i) = style { memes()[i as usize].name.as_str() } else { "" };
            let nyan = name.to_lowercase().contains("nyan");
            let (colors, fx) = theme(name).map_or((own, STARS), |(colors, fx)| (Some(colors), fx));
            // Nyan Cat flies in the middle of its ribbon, the others stand on the bar
            let lift = if nyan { (h / 2.0 - 22.0).max(0.0) } else { picture_lift(k) };
            let trail = match colors.filter(|_| bar.tinted) {
                _ if nyan && bar.tinted => vec![bar.ribbon(x - w * 0.2, lift)],
                Some([from, to]) => bar.band(x, rgb(from).into(), rgb(to).into()),
                None => bar.band(x, bar.accent, bar.accent),
            };
            let mut figure = if bar.effects { bar.flying(fx, x, w, h, lift) } else { Vec::new() };
            figure.push(img(ImageSource::Render(picture)).absolute().left(px(x - w / 2.0)).top(px((bar.h - h) / 2.0 - lift)).w(px(w)).h(px(h)).into_any_element());
            (trail, figure)
        }
    };
    Some(Played { trail, figure })
}

// ---- pictures: the user's own and the memes ---------------------------------

/// A picture's frames with their durations in ms.
type Frames = Vec<(Arc<RenderImage>, u32)>;
/// The two colours a picture gives its bar.
type Colors = Option<[u32; 2]>;

enum Slot {
    /// waits for the reading thread
    Wanted,
    Missing,
    Ready(Frames, Colors),
}

struct Pictures {
    list: Vec<(BarStyle, Slot)>,
    /// a thread is reading the wanted ones
    reading: bool,
}

static PICTURES: Mutex<Pictures> = Mutex::new(Pictures { list: Vec::new(), reading: false });
/// Larger files are hardly meant as a small figure.
const CUSTOM_LIMIT: u64 = 20 << 20;

fn custom_path() -> PathBuf {
    store::data_dir().join("progress-picture")
}

fn read_picture(style: BarStyle) -> Option<Frames> {
    let path = match style {
        BarStyle::Meme(i) => memes().get(i as usize)?.path.clone(),
        _ => custom_path(),
    };
    if std::fs::metadata(&path).ok()?.len() > CUSTOM_LIMIT {
        return None;
    }
    read_frames(&std::fs::read(path).ok()?)
}

pub(crate) fn has_custom() -> bool {
    match PICTURES.lock().list.iter().find(|(s, _)| *s == BarStyle::Custom) {
        Some((_, Slot::Ready(..))) => true,
        Some((_, Slot::Missing)) => false,
        _ => custom_path().is_file(),
    }
}

/// Keeps a copy of `path` as the user's own figure. Returns the images it replaces
/// (for the caller to free), or None when `path` isn't a picture. Slow: not on the UI thread.
pub(crate) fn set_custom(path: &std::path::Path) -> Option<Vec<Arc<RenderImage>>> {
    if std::fs::metadata(path).ok()?.len() > CUSTOM_LIMIT {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let frames = read_frames(&bytes)?;
    std::fs::write(custom_path(), bytes).ok()?;
    let mut p = PICTURES.lock();
    let old = take(&mut p.list, |s| s == BarStyle::Custom);
    p.list.push((BarStyle::Custom, ready(frames)));
    Some(old)
}

/// Forgets every picture but the one in use, and returns their images for the caller to free.
pub(crate) fn forget_unused() -> Vec<Arc<RenderImage>> {
    let used = current();
    take(&mut PICTURES.lock().list, |s| s != used)
}

fn take(list: &mut Vec<(BarStyle, Slot)>, which: impl Fn(BarStyle) -> bool) -> Vec<Arc<RenderImage>> {
    let mut images = Vec::new();
    list.retain_mut(|(style, slot)| {
        let gone = which(*style);
        if let (true, Slot::Ready(frames, _)) = (gone, slot) {
            images.extend(frames.drain(..).map(|(picture, _)| picture));
        }
        !gone
    });
    images
}

/// Whether pictures that were asked for are still being read.
pub(crate) fn reading() -> bool {
    PICTURES.lock().reading
}

fn ready(frames: Frames) -> Slot {
    let colors = frames[frames.len() / 2].0.as_bytes(0).and_then(colors_of);
    Slot::Ready(frames, colors)
}

fn read_frames(bytes: &[u8]) -> Option<Frames> {
    // twice the drawn height, for a sharp picture on a high-density screen or a large figure
    crate::ui::image_cache::small_frames(bytes, PICTURE_H as u32 * 2)
}

/// The frame to show at `time`, its width and the picture's colours. A picture is read when it is first
/// asked for, one after another and off the UI thread; until then this is None.
fn picture_at(style: BarStyle, time: f64) -> Option<(Arc<RenderImage>, f32, Colors)> {
    let mut p = PICTURES.lock();
    match p.list.iter().find(|(s, _)| *s == style) {
        Some((_, Slot::Ready(frames, colors))) => {
            let picture = &frames[frame_at(frames.iter().map(|f| f.1), time)].0;
            let size = picture.size(0);
            let w = PICTURE_H * size.width.0 as f32 / size.height.0.max(1) as f32;
            return Some((picture.clone(), w, *colors));
        }
        Some(_) => return None,
        None => p.list.push((style, Slot::Wanted)),
    }
    if !std::mem::replace(&mut p.reading, true) {
        std::thread::spawn(|| loop {
            let next = {
                let mut p = PICTURES.lock();
                let next = p.list.iter().find(|(_, slot)| matches!(slot, Slot::Wanted)).map(|(s, _)| *s);
                p.reading = next.is_some();
                next
            };
            let Some(style) = next else { return };
            // a damaged file must not leave the others waiting
            let slot = std::panic::catch_unwind(|| read_picture(style)).ok().flatten().map_or(Slot::Missing, ready);
            let mut p = PICTURES.lock();
            // one that was chosen or forgotten meanwhile stays as it is
            if let Some((_, waiting)) = p.list.iter_mut().find(|(s, w)| *s == style && matches!(w, Slot::Wanted)) {
                *waiting = slot;
            }
        });
    }
    None
}

/// Which of the frames (durations in ms) shows at `time` seconds.
fn frame_at(durations: impl Iterator<Item = u32> + Clone, time: f64) -> usize {
    let total: u64 = durations.clone().map(u64::from).sum();
    let mut at = (time.max(0.0) * 1000.0) as u64 % total.max(1);
    for (i, ms) in durations.enumerate() {
        if at < ms as u64 {
            return i;
        }
        at -= ms as u64;
    }
    0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{BarStyle, DRAWINGS, STYLES, drawing, frame_at, has_figure, read_frames, read_memes, colors_of, theme};

    /// A GIF of `n` frames of its own colour, 70 ms each.
    pub(crate) fn gif(n: u8, w: u32, h: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for i in 0..n {
                let picture = image::RgbaImage::from_fn(w, h, |x, y| {
                    let r = (x as f32 / w as f32 - 0.5).hypot(y as f32 / h as f32 - 0.5);
                    image::Rgba(if r < 0.48 { [255 - i * 40, 60 + i * 50, 200, 255] } else { [0, 0, 0, 0] })
                });
                encoder.encode_frame(image::Frame::from_parts(picture, 0, 0, image::Delay::from_numer_denom_ms(70, 1))).unwrap();
            }
        }
        bytes
    }

    #[test]
    fn a_gif_of_the_users_own_is_kept_small_with_its_timing() {
        let frames = read_frames(&gif(3, 200, 100)).unwrap();
        assert_eq!(frames.len(), 3);
        // twice as wide as tall, without the empty edge round it
        assert!(frames.iter().all(|(picture, ms)| *ms == 70 && picture.size(0).height.0 == 80 && (155..=165).contains(&picture.size(0).width.0)));
        assert!(read_frames(b"not a picture").is_none());
    }

    #[test]
    fn every_drawing_is_there_and_every_style_has_its_own_key() {
        for name in DRAWINGS {
            assert!(drawing(name).unwrap().starts_with(b"<svg"), "{name}");
        }
        for (i, (key, style, _)) in STYLES.iter().enumerate() {
            assert!(STYLES[..i].iter().all(|(k, s, _)| k != key && s != style), "{key}");
        }
        assert!(!has_figure(BarStyle::Classic) && has_figure(BarStyle::Rocket) && has_figure(BarStyle::Meme(0)));
    }

    #[test]
    fn a_bar_takes_the_colours_of_its_meme_or_picture() {
        // the longer name first: a banana cat isn't the dancing banana
        assert_eq!(theme("Banana Cat").unwrap().0, [0xFFF07A, 0xF5B400]);
        assert_ne!(theme("Dancing Banana"), theme("Banana Cat"));
        assert_ne!(theme("Dancing Doge"), theme("Doge"));
        assert!(theme("My cousin").is_none());
        // mostly blue with some red, then grey, then empty
        let mut picture = [230, 90, 20, 255].repeat(60);
        picture.extend([20, 20, 220, 255].repeat(20));
        for c in colors_of(&picture).unwrap() {
            assert!(c & 0xFF > c >> 16, "{c:06x}");
        }
        assert!(colors_of(&[120, 120, 120, 255].repeat(80)).is_none());
        assert!(colors_of(&[230, 90, 20, 0].repeat(80)).is_none());
    }

    #[test]
    fn memes_are_named_and_sorted_by_their_files() {
        let dir = std::env::temp_dir().join(format!("streamtube-memes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["02 Pop Cat.gif", "01 Nyan Cat.GIF", "notes.txt", "67.png", "03 Pop Cat.webp"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let names: Vec<String> = read_memes(&dir).into_iter().map(|m| m.name).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["Nyan Cat", "Pop Cat", "67"]);
        assert!(read_memes(&dir).is_empty());
    }

    #[test]
    fn a_picture_runs_by_the_video_clock() {
        let ms = [100, 50, 100];
        let at = |t: f64| frame_at(ms.into_iter(), t);
        assert_eq!([at(0.0), at(0.11), at(0.2), at(0.26), at(-1.0)], [0, 1, 2, 0, 0]);
    }
}
