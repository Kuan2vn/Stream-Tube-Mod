//! Looks of the seek bar's played part: the plain one, and a few with a figure in
//! place of the round handle. The figures are drawn for this app (`assets/bar`).
//!
//! What moves takes its step from the video's own clock. The player is drawn again
//! for every video frame anyway, so an animated bar costs no extra redraw, and it
//! stands still with the video.
use crate::store;
use gpui_kit::*;

use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum BarStyle {
    Classic,
    Rainbow,
    RainbowCat,
    PopCat,
    Rocket,
    Duck,
    Dachshund,
    /// A picture or GIF of the user's own
    Custom,
}

/// Setting value, style and name, in the order the settings show them.
pub(crate) const STYLES: &[(&str, BarStyle, &str)] = &[
    ("classic", BarStyle::Classic, "Classic"),
    ("rainbow", BarStyle::Rainbow, "Rainbow"),
    ("rainbow-cat", BarStyle::RainbowCat, "Rainbow cat"),
    ("pop-cat", BarStyle::PopCat, "Pop cat"),
    ("rocket", BarStyle::Rocket, "Rocket"),
    ("duck", BarStyle::Duck, "Rubber duck"),
    ("dachshund", BarStyle::Dachshund, "Long dachshund"),
    ("custom", BarStyle::Custom, "Your own GIF"),
];

pub(crate) fn current() -> BarStyle {
    let s = store::settings_snapshot();
    STYLES.iter().find(|(key, ..)| *key == s.progress_style).map_or(BarStyle::Classic, |(_, style, _)| *style)
}

const RAINBOW: [u32; 6] = [0xFF3B30, 0xFF9500, 0xFFD60A, 0x34C759, 0x0A84FF, 0xAF52DE];
/// How tall the figures are, and how wide for that (the drawings are twice as large).
const FIGURE_H: f32 = 30.0;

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
drawings!("cat-0", "cat-1", "pop-0", "pop-1", "rocket-0", "rocket-1", "duck-0", "duck-1", "dog-0", "dog-1", "tail-0", "tail-1");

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

    /// A drawing with its centre at `x`, `lift` px above the bar's.
    fn figure(&self, name: &str, step: usize, x: f32, w: f32, lift: f32) -> AnyElement {
        img(SharedString::from(format!("bar/{name}-{step}.svg")))
            .absolute()
            .left(px(x - w / 2.0))
            .top(px((self.h - FIGURE_H) / 2.0 - lift))
            .w(px(w))
            .h(px(FIGURE_H))
            .into_any_element()
    }
}

/// How far the figure reaches above the bar (what floats over the handle keeps clear).
pub(crate) fn reach(style: BarStyle) -> f32 {
    match style {
        BarStyle::Classic | BarStyle::Rainbow => 0.0,
        BarStyle::Duck => 25.0,
        _ => 18.0,
    }
}

/// Whether the style draws its own handle.
pub(crate) fn has_figure(style: BarStyle) -> bool {
    reach(style) > 0.0
}

/// The played part of the bar in this style, None for the plain one (or a picture
/// that isn't there). Everything is placed inside the bar's own box.
pub(crate) fn played(style: BarStyle, bar: Bar) -> Option<Played> {
    if bar.w < 1.0 {
        return None;
    }
    let x = bar.w * bar.frac.clamp(0.0, 1.0);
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
        BarStyle::RainbowCat => {
            let flap = bar.step(5.0);
            let lift = 1.0 + bar.bob(1.1, 1.5);
            let trail = bar.strip(0.0, x - 8.0, 14.0).child(canvas(|_, _, _| {}, move |b, _, window, _| {
                // pieces that step up and down by turns, like a ribbon in the wind
                const PIECE: f32 = 14.0;
                let (w, stripe) = (f32::from(b.size.width), 2.0);
                let pieces = (w / PIECE).ceil() as usize;
                for i in 0..pieces {
                    // counted from the cat, so the ribbon follows it instead of flickering
                    let right = w - i as f32 * PIECE;
                    let left = (right - PIECE).max(0.0);
                    let up = if (i + flap) % 2 == 0 { 0.0 } else { 1.5 };
                    for (n, color) in RAINBOW.into_iter().enumerate() {
                        let at = Bounds::new(point(b.origin.x + px(left), b.origin.y + px(up + n as f32 * stripe)), size(px(right - left), px(stripe)));
                        window.paint_quad(fill(at, rgb(color)));
                    }
                }
            }).size_full());
            (vec![trail.into_any_element()], vec![bar.figure("cat", flap, x, 43.0, lift)])
        }
        BarStyle::PopCat => {
            // a quick pop twice a second, and open wide while dragged
            let open = bar.held || (bar.time * 2.0).rem_euclid(1.0) < 0.42;
            (vec![bar.strip(0.0, x, bar.h).bg(bar.accent).into_any_element()], vec![bar.figure("pop", open as usize, x, FIGURE_H, if open { 2.5 } else { 1.0 })])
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
                let (at, r) = (x - 24.0 - age * 40.0, 2.0 + age * 3.5);
                if at > r {
                    trail.push(bar.strip(at - r, at + r, r * 2.0).rounded_full().bg(hsla(0., 0., 1., 0.55 * (1.0 - age))).into_any_element());
                }
            }
            (trail, vec![bar.figure("rocket", bar.step(9.0), x, 45.0, bar.bob(2.0, 0.7))])
        }
        BarStyle::Duck => {
            let phase = bar.time as f32 * 5.0;
            let water = |from: f32| bar.strip(from.max(0.0), x, 11.0).child(canvas(|_, _, _| {}, move |b, _, window, _| {
                let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
                let wave = |color: Hsla, top: f32, shift: f32, window: &mut Window| {
                    let mut path = PathBuilder::fill();
                    path.move_to(point(px(x0), px(y0 + h)));
                    let n = (w / 5.0).ceil().max(1.0) as usize;
                    for i in 0..=n {
                        let at = w * i as f32 / n as f32;
                        path.line_to(point(px(x0 + at), px(y0 + top + ((w - at) * 0.24 + phase + shift).sin() * 1.3)));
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
            let duck = bar.figure("duck", bar.step(1.6), x - 12.0, 34.0, 10.0 + bar.bob(0.8, 1.0));
            (vec![water(0.0)], vec![duck, water(x - 32.0)])
        }
        BarStyle::Dachshund => {
            // the longer the video has played, the longer the dog
            let (front, back) = (36.0, 18.0);
            let head = x.max(back + front / 2.0 - 2.0);
            let (from, to) = (back - 1.5, head - front / 2.0 + 1.5);
            let step = bar.step(6.0);
            let hop = 3.0 + bar.bob(3.0, 0.5);
            // the back's line in the drawings runs from 28 to 50 of 64
            let at = |y: f32| (bar.h - FIGURE_H) / 2.0 - hop + y * FIGURE_H / 64.0;
            let band = |a: f32, b: f32, color: u32| div().absolute().left(px(from)).w(px((to - from).max(0.0))).top(px(at(a))).h(px((b - a) * FIGURE_H / 64.0)).bg(rgb(color)).into_any_element();
            (
                vec![band(26.7, 51.3, 0x2B1B12), band(29.3, 48.7, 0xA9662F), band(44.0, 48.0, 0xD9985A)],
                vec![bar.figure("tail", step, back / 2.0, back, hop), bar.figure("dog", step, head, front, hop)],
            )
        }
        BarStyle::Custom => {
            let (picture, w) = custom_frame(bar.time)?;
            let picture = img(ImageSource::Render(picture)).absolute().left(px(x - w / 2.0)).top(px((bar.h - FIGURE_H) / 2.0 - 3.0)).w(px(w)).h(px(FIGURE_H));
            (vec![bar.strip(0.0, x, bar.h).bg(bar.accent).into_any_element()], vec![picture.into_any_element()])
        }
    };
    Some(Played { trail, figure })
}

// ---- the user's own picture ------------------------------------------------

/// The picture's frames with their durations in ms.
type Frames = Vec<(Arc<RenderImage>, u32)>;

enum Custom {
    Unread,
    Reading,
    Missing,
    Ready(Frames),
}

static CUSTOM: Mutex<Custom> = Mutex::new(Custom::Unread);
/// Larger files are hardly meant as a small figure.
const CUSTOM_LIMIT: u64 = 20 << 20;

fn custom_path() -> std::path::PathBuf {
    store::data_dir().join("progress-picture")
}

pub(crate) fn has_custom() -> bool {
    match &*CUSTOM.lock() {
        Custom::Ready(_) => true,
        Custom::Missing => false,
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
    Some(match std::mem::replace(&mut *CUSTOM.lock(), Custom::Ready(frames)) {
        Custom::Ready(old) => old.into_iter().map(|(picture, _)| picture).collect(),
        _ => Vec::new(),
    })
}

/// Reads the user's picture unless that has been done. Slow: not on the UI thread.
pub(crate) fn load_custom() {
    {
        let mut custom = CUSTOM.lock();
        if !matches!(*custom, Custom::Unread) {
            return;
        }
        *custom = Custom::Reading;
    }
    let frames = std::fs::read(custom_path()).ok().and_then(|bytes| read_frames(&bytes));
    let mut custom = CUSTOM.lock();
    // a picture chosen meanwhile stays
    if matches!(*custom, Custom::Reading) {
        *custom = frames.map_or(Custom::Missing, Custom::Ready);
    }
}

fn read_frames(bytes: &[u8]) -> Option<Frames> {
    // twice the drawn height, for a sharp picture on a high-density screen
    crate::ui::image_cache::small_frames(bytes, FIGURE_H as u32 * 2)
}

/// The frame to show at `time`, and its width. The file is read once, off the UI thread.
fn custom_frame(time: f64) -> Option<(Arc<RenderImage>, f32)> {
    match &*CUSTOM.lock() {
        Custom::Ready(frames) => {
            let picture = &frames[frame_at(frames.iter().map(|f| f.1), time)].0;
            let size = picture.size(0);
            let w = FIGURE_H * size.width.0 as f32 / size.height.0.max(1) as f32;
            Some((picture.clone(), w))
        }
        Custom::Unread => {
            std::thread::spawn(load_custom);
            None
        }
        _ => None,
    }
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
    use super::{BarStyle, DRAWINGS, STYLES, drawing, frame_at, has_figure, read_frames};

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
        assert!(frames.iter().all(|(picture, ms)| *ms == 70 && picture.size(0).width.0 == 120 && picture.size(0).height.0 == 60));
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
        assert!(!has_figure(BarStyle::Classic) && has_figure(BarStyle::PopCat));
    }

    #[test]
    fn a_picture_runs_by_the_video_clock() {
        let ms = [100, 50, 100];
        let at = |t: f64| frame_at(ms.into_iter(), t);
        assert_eq!([at(0.0), at(0.11), at(0.2), at(0.26), at(-1.0)], [0, 1, 2, 0, 0]);
    }
}
