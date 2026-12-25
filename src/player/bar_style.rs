//! Looks of the seek bar's played part: the plain one, glowing ones (`bar_light`,
//! `bar_scene`), and a few with a figure in place of the round handle: drawings of this app's own (`assets/bar`), a picture the
//! user picks, or the memes in the `memes` folder of the data directory. None of
//! those come with the app: the pictures belong to their makers.
//!
//! What moves takes its step from the video's own clock. The player is drawn again
//! for every video frame anyway, so an animated bar costs no extra redraw, and it
//! stands still with the video.
use super::bar_light;
pub(crate) use super::bar_scene::Shine;
use super::bar_scene::{self, Ahead, Scene};
use crate::store;
use gpui_kit::*;

use parking_lot::{Mutex, RwLock};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum BarStyle {
    Classic,
    Light(Shine),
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
    ("light", BarStyle::Light(Shine::Trail), "Light trail"),
    ("flow", BarStyle::Light(Shine::Flow), "Flowing colours"),
    ("neon", BarStyle::Light(Shine::Neon), "Neon tube"),
    ("wave", BarStyle::Light(Shine::Wave), "Wave"),
    ("fire", BarStyle::Light(Shine::Fire), "Fire"),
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
pub(crate) const MEME_LIMIT: usize = 200;
pub(crate) const PICTURE_KINDS: [&str; 5] = ["gif", "webp", "png", "jpg", "jpeg"];

pub(crate) struct Meme {
    pub name: String,
    path: PathBuf,
}

impl Meme {
    pub(crate) fn key(&self) -> String {
        format!("{MEME}{}", self.name)
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub(crate) fn file_name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

pub(crate) fn memes_dir() -> PathBuf {
    store::data_dir().join("memes")
}

type Memes = &'static [&'static Meme];

fn known_memes() -> &'static RwLock<Memes> {
    static MEMES: OnceLock<RwLock<Memes>> = OnceLock::new();
    MEMES.get_or_init(|| RwLock::new(keep(read_memes(&memes_dir()).into_iter().map(|m| &*Box::leak(Box::new(m))).collect())))
}

/// The list lives as long as the app; there is a new one only when an import adds pictures.
fn keep(memes: Vec<&'static Meme>) -> Memes {
    Box::leak(memes.into_boxed_slice())
}

/// The pictures in the memes folder, in the order of their file names, then those added
/// since: a `BarStyle::Meme` keeps its place. The folder is read at the start and after
/// an import, so a file put there by hand shows after a restart.
pub(crate) fn memes() -> Memes {
    *known_memes().read()
}

/// Adds the pictures that came into the memes folder meanwhile. Slow: not on the UI thread.
pub(crate) fn find_new_memes() {
    let found = read_memes(&memes_dir());
    let mut known = known_memes().write();
    let mut all = known.to_vec();
    for meme in found {
        if all.len() < MEME_LIMIT && all.iter().all(|m| m.name != meme.name) {
            all.push(Box::leak(Box::new(meme)));
        }
    }
    if all.len() > known.len() {
        *known = keep(all);
    }
}

/// "01 Nyan Cat.gif" is Nyan Cat: the number only sorts.
pub(crate) fn meme_name_of(file: &std::path::Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = stem.trim_start_matches(|c: char| c.is_ascii_digit() || " .-_".contains(c)).trim();
    if name.is_empty() { stem } else { name.to_string() }
}

pub(crate) fn read_memes(dir: &std::path::Path) -> Vec<Meme> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| {
        let kind = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
        PICTURE_KINDS.iter().any(|k| kind.eq_ignore_ascii_case(k)) && p.is_file()
    }).collect();
    files.sort();
    let mut memes: Vec<Meme> = Vec::new();
    for path in files {
        let name = meme_name_of(&path);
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
    pub accent: Hsla,
    /// how large the figure is, 1 for normal
    pub k: f32,
    /// the picture's own colours instead of the accent
    pub tinted: bool,
    /// glow, shine and the small things that fly off the figure
    pub effects: bool,
    pub light: Light,
    /// how large the light is on the screen, less than 1 in a small window
    pub zoom: f32,
    /// it lies on the lower edge of the picture, where a figure has to stand higher
    pub on_edge: bool,
}

/// How the glowing bars shine.
#[derive(Clone, Copy)]
pub(crate) struct Light {
    /// from the handle to the start of the bar, None for the accent
    pub colors: Option<[u32; 3]>,
    /// how bright and how long the light is, 1 for normal
    pub power: f32,
    pub length: f32,
}

const WARM: [u32; 3] = [0xFF8A1F; 3];

/// Colours for the glowing bars: setting value, name, and the colours from the handle back.
pub(crate) const MIXES: &[(&str, &str, [u32; 3])] = &[
    ("warm", "Warm orange", WARM),
    ("sunset", "Sunset", [0xFFD166, 0xFF9147, 0xFF4E6A]),
    ("aurora", "Aurora", [0x22D3EE, 0x7A5CFF, 0xFF5EDB]),
    ("sea", "Sea", [0x2DD4BF, 0x38A3FF, 0x6D7BFF]),
    ("candy", "Candy", [0xFF7EB6, 0xFFB3D1, 0xA78BFA]),
    ("violet", "Violet", [0xE879F9, 0xA855F7, 0x6366F1]),
    ("forest", "Young leaves", [0xFDE047, 0xA3E635, 0x34D399]),
    ("ember", "Embers", [0xFFD9A0, 0xFF8A1F, 0xFF3B2F]),
    ("gold", "Gold", [0xFFF0B3, 0xFFC533, 0xD98A00]),
    ("ice", "Ice", [0xE0F7FF, 0x7DD3FC, 0x38BDF8]),
    ("rainbow", "Rainbow", [0xFF5E5B, 0x4ADE80, 0x5B8CFF]),
];

/// The colours chosen in the settings, None for the accent.
pub(crate) fn chosen_mix(s: &store::Settings) -> Option<[u32; 3]> {
    if s.progress_light == "own" {
        return Some(s.progress_light_own);
    }
    MIXES.iter().find(|m| m.0 == s.progress_light).map(|m| m.2)
}

pub(crate) fn to_rgb(c: Hsla) -> u32 {
    let c = Rgba::from(c);
    [c.r, c.g, c.b].into_iter().fold(0u32, |all, v| all << 8 | (v.clamp(0.0, 1.0) * 255.0).round() as u32)
}

/// The colours a glowing bar takes, from the handle back.
fn light_colors(shine: Shine, chosen: Option<[u32; 3]>, accent: Hsla) -> [u32; 3] {
    let (chosen, accent) = match chosen {
        // orange is what fire looks like by itself
        Some(WARM) => (None, rgb(WARM[0]).into()),
        // a single colour gets its neighbours where the bar runs through several
        Some([a, b, c]) if a == b && b == c && shine != Shine::Fire => (None, rgb(a).into()),
        _ => (chosen, accent),
    };
    match (shine, chosen) {
        // real fire, unless it was given colours: then hot at the tips and dark at the root
        (Shine::Fire, None) => bar_scene::FIRE,
        (Shine::Fire, Some([a, b, c])) => {
            let a = Hsla::from(rgb(a));
            let c = Hsla::from(rgb(c));
            [to_rgb(Hsla { l: a.l + (1.0 - a.l) * 0.55, ..a }), b, to_rgb(Hsla { l: c.l * 0.7, ..c })]
        }
        (_, Some(colors)) => colors,
        // its neighbours on the colour wheel
        (Shine::Flow | Shine::Wave, None) => [0.0, -38.0, 42.0].map(|by| to_rgb(Hsla { h: (accent.h + by / 360.0).rem_euclid(1.0), ..accent })),
        (_, None) => [to_rgb(accent); 3],
    }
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
    /// what the meme says, a few words at a time
    Words(&'static [&'static str]),
    Nothing,
}

const NOTES: Fx = Fx::Sign("\u{266A}", &[0xFFFFFF, 0xFF8AC4, 0x8AD8FF, 0xFFE07A]);
const STARS: Fx = Fx::Sign("\u{2726}", &[0xFFFFFF, 0xFFE07A]);
const HEARTS: Fx = Fx::Sign("\u{2665}", &[0xFF4F87, 0xFF9EC4]);
const MARKS: Fx = Fx::Sign("?", &[0xFFFFFF, 0xC9BBFF]);

/// What a meme brings to its bar.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Theme {
    /// from the start of the bar to the figure
    colors: [u32; 2],
    scene: Scene,
    ahead: Ahead,
    fx: Fx,
    /// what the part that hasn't played looks like, when not the usual grey
    track: Option<u32>,
}

const fn theme_of(a: u32, b: u32, scene: Scene, ahead: Ahead, fx: Fx) -> Theme {
    Theme { colors: [a, b], scene, ahead, fx, track: None }
}

impl Theme {
    const fn on(self, track: u32) -> Theme {
        Theme { track: Some(track), ..self }
    }
}

/// Bars that go with well-known memes, by a part of the name (the first that fits counts).
const THEMES: &[(&str, Theme)] = &[
    ("nyan", theme_of(0xFF9BFF, 0xFF3399, Scene::Ribbon, Ahead::Stars, Fx::Nothing).on(0x0F4D8F)),
    ("pop cat", theme_of(0xFFB3C9, 0xFF3D73, Scene::Beads, Ahead::Pellets(0xFFB3C9), Fx::Bubbles(0xFFB3C9)).on(0x5A3A44)),
    ("oiia", theme_of(0x39FF88, 0xB14CFF, Scene::Helix, Ahead::Nothing, NOTES)),
    ("happy", theme_of(0xFFC247, 0xFF4F9A, Scene::Dance, Ahead::Nothing, Fx::Confetti)),
    ("banana cat", theme_of(0xFFF07A, 0xF5B400, Scene::Banana, Ahead::Treats("\u{1F34C}"), Fx::Drops(0x6EC8FF))),
    ("huh", theme_of(0xD5CBFF, 0x7A66E8, Scene::Voice, Ahead::Nothing, MARKS)),
    ("bongo", theme_of(0xFFFFFF, 0xFF8FBE, Scene::Piano, Ahead::Nothing, NOTES)),
    ("kitten", theme_of(0xFFD6A6, 0xFF7750, Scene::Paws, Ahead::Nothing, HEARTS)),
    ("loading", theme_of(0xE4E8EE, 0x6F7F98, Scene::Stripes, Ahead::Nothing, Fx::Nothing)),
    ("crying", theme_of(0xA8DEFF, 0x2A78E4, Scene::Flood, Ahead::Nothing, Fx::Drops(0x8FD3FF))),
    ("dancing doge", theme_of(0xFFDF85, 0xEC7F31, Scene::Tiles, Ahead::Nothing, NOTES)),
    ("doge", theme_of(0xD9A441, 0xF8E2A0, Scene::Light(Shine::Flow), Ahead::Coins, Fx::Words(&["wow", "much video", "very progress", "such seek", "so smooth"])).on(0x4A3A1C)),
    ("cheems", theme_of(0xFFE08A, 0xFFB01F, Scene::Cheese, Ahead::Treats("\u{1F354}"), Fx::Words(&["cheemsburbger", "mmmburger", "bomk"]))),
    ("toothless", theme_of(0x5566FF, 0x17E5C0, Scene::Bolts, Ahead::Nothing, NOTES)),
    ("banana", theme_of(0xC98A3A, 0x8E2DE2, Scene::Jelly, Ahead::Treats("\u{1F95C}"), Fx::Confetti)),
    ("pedro", theme_of(0xFF5FA2, 0x6E55FF, Scene::Hoops, Ahead::Nothing, NOTES)),
    ("coffin", theme_of(0x96602B, 0xF8DC7C, Scene::Beat, Ahead::Nothing, NOTES)),
    ("rick", theme_of(0xFF4FB0, 0x35C6FF, Scene::Rails, Ahead::Nothing, HEARTS)),
    ("chill", theme_of(0x9BE3D2, 0x37907F, Scene::Swell, Ahead::Nothing, Fx::Puffs)),
    ("tung", theme_of(0xD08A4E, 0x8A4518, Scene::Log, Ahead::Nothing, Fx::Words(&["TUNG", "TUNG", "TUNG", "SAHUR!"]))),
    ("hamster", theme_of(0xC6CFDB, 0x5A7FB0, Scene::Strings, Ahead::Treats("\u{1F33B}"), Fx::Drops(0x8FD3FF))),
    ("monkey", theme_of(0xE8623A, 0x35A78C, Scene::Eyes, Ahead::Nothing, Fx::Drops(0xBFE8FF))),
    ("dat boi", theme_of(0x9CFF6B, 0x179A3C, Scene::Road, Ahead::Nothing, Fx::Words(&["here come dat boi", "o waddup!"]))),
    ("sonic", theme_of(0x4FC3FF, 0x1238E0, Scene::Hill, Ahead::Rings, Fx::Nothing)),
    ("among", theme_of(0x8CFF9A, 0x2FC94F, Scene::Tasks, Ahead::Nothing, Fx::Words(&["sus", "red is sus", "?!"]))),
    ("shrek", theme_of(0xCBE85A, 0x5A8D18, Scene::Slime, Ahead::Treats("\u{1F9C5}"), Fx::Bubbles(0xB6D94C))),
    ("parrot", theme_of(0xFFD54A, 0xFF5FD2, Scene::Dance, Ahead::Nothing, Fx::Confetti)),
    ("fine", theme_of(0xFF5A1F, 0xFFB52E, Scene::Light(Shine::Fire), Ahead::Nothing, Fx::Words(&["this is fine."])).on(0x4A1F12)),
    ("troll", theme_of(0xD8D8D8, 0xFFFFFF, Scene::Scribble, Ahead::Nothing, Fx::Words(&["problem?"]))),
    ("pepe", theme_of(0x4F9A3A, 0x8ED05A, Scene::Light(Shine::Flow), Ahead::Nothing, Fx::Words(&["feels good man"])).on(0x1F3A24)),
    ("chipmunk", theme_of(0xE39A4A, 0xE39A4A, Scene::Light(Shine::Trail), Ahead::Nothing, Fx::Nothing).on(0x3A2616)),
];

fn theme(name: &str) -> Option<Theme> {
    let name = name.to_lowercase();
    THEMES.iter().find(|(part, _)| name.contains(part)).map(|(_, theme)| *theme)
}

fn meme_name(style: BarStyle) -> &'static str {
    if let BarStyle::Meme(i) = style { memes()[i as usize].name.as_str() } else { "" }
}

/// Whether the plain bar would show through the played part, which then goes without it.
pub(crate) fn hollow(style: BarStyle, tinted: bool) -> bool {
    match style {
        BarStyle::Light(shine) => Scene::Light(shine).hollow(),
        BarStyle::Meme(_) => tinted && theme(meme_name(style)).is_some_and(|t| t.scene.hollow()),
        _ => false,
    }
}

/// The bar under the played part: grey, or what goes with the meme.
pub(crate) fn track(style: BarStyle, tinted: bool) -> Hsla {
    match theme(meme_name(style)).filter(|_| tinted).and_then(|t| t.track) {
        Some(c) => Hsla::from(rgb(c)).opacity(0.72),
        None => hsla(0., 0., 1., 0.25),
    }
}

/// How far a bar `h` px tall on the lower edge of a picture has to stand above it, so
/// that what hangs below its middle still shows.
pub(crate) fn stands(style: BarStyle, tinted: bool, h: f32, k: f32) -> f32 {
    let hangs = match style {
        BarStyle::Light(shine) => Scene::Light(shine).hangs(),
        BarStyle::Meme(_) if tinted => theme(meme_name(style)).map_or(0.0, |t| t.scene.hangs()),
        _ => 0.0,
    };
    (hangs * k - h / 2.0).max(0.0)
}

/// The played part as a thin line without light or figure, from its start to its end.
pub(crate) fn plain_colors(style: BarStyle, s: &store::Settings, accent: Hsla) -> [Hsla; 3] {
    match style {
        BarStyle::Light(shine) => {
            let [end, middle, start] = light_colors(shine, chosen_mix(s), accent);
            [start, middle, end].map(|c| rgb(c).into())
        }
        BarStyle::Meme(_) if s.progress_tinted => theme(meme_name(style)).map_or([accent; 3], |t| {
            let [a, b] = t.colors;
            [rgb(a).into(), bar_scene::mix(a, b, 0.5), rgb(b).into()]
        }),
        _ => [accent; 3],
    }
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
    /// A bar `w` by `h` px as the settings `s` want it, with a figure of size `k`.
    pub(crate) fn new(w: f32, h: f32, k: f32, frac: f32, time: f64, accent: Hsla, s: &store::Settings) -> Self {
        let light = Light {
            colors: chosen_mix(s),
            power: s.progress_light_power.clamp(30, 200) as f32 / 100.0,
            length: s.progress_light_length.clamp(40, 200) as f32 / 100.0,
        };
        Bar { w, h, frac, time, accent, k, tinted: s.progress_tinted, effects: s.progress_effects && s.animations, light, zoom: 1.0, on_edge: false }
    }

    /// With `part` of its light showing, as while it is dragged.
    pub(crate) fn dimmed(mut self, part: f32) -> Self {
        self.light.power *= part;
        self.light.length *= part;
        self
    }

    /// Where the played part ends, in px.
    pub(crate) fn x(&self) -> f32 {
        self.w * self.frac.clamp(0.0, 1.0)
    }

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
        if let Fx::Words(words) = fx {
            return self.saying(words, x, w, h, lift);
        }
        let k = self.k;
        let middle = self.h / 2.0 - lift;
        let mut all = Vec::new();
        for i in 0..N {
            // each on its own course, evenly spread in time
            let own = (i as f32 * 0.618).fract();
            let age = (self.time * 0.5 + i as f64 / N as f64).rem_euclid(1.0) as f32;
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
                Fx::Words(_) | Fx::Nothing => continue,
            };
            if at > 4.0 && alpha > 0.02 {
                all.push(piece.into_any_element());
            }
        }
        all
    }

    /// Words that come up behind a figure one after another and float away.
    fn saying(&self, words: &'static [&'static str], x: f32, w: f32, h: f32, lift: f32) -> Vec<AnyElement> {
        const COLORS: [u32; 5] = [0xFF5EDB, 0x4ADE80, 0x5BB8FF, 0xFFD166, 0xFF7A45];
        let k = self.k;
        let mut all = Vec::new();
        for i in 0..2 {
            let life = self.time * 0.42 + i as f64 * 0.5;
            let (age, n) = (life.rem_euclid(1.0) as f32, life as usize * 2 + i);
            let word = words[n % words.len()];
            let wide = 130.0 * k;
            let right = x - w * 0.45 - (4.0 + bar_light::hash(n as i32) * 40.0 + age * 14.0) * k;
            // not enough room for it yet
            if right < word.len() as f32 * 7.5 * k {
                continue;
            }
            // two rows above the bar, so they never meet
            let _ = (h, lift);
            let top = -(27.0 + 19.0 * (n % 2) as f32 + age * 7.0) * k;
            let alpha = bar_light::smooth(0.0, 0.12, age) * (1.0 - bar_light::smooth(0.72, 1.0, age));
            all.push(
                div()
                    .absolute()
                    .left(px(right - wide))
                    .top(px(top))
                    .w(px(wide))
                    .h(px(17.0 * k))
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .font_family("Comic Sans MS")
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(13.0 * k))
                    .line_height(px(17.0 * k))
                    .text_color(Hsla::from(rgb(COLORS[n % COLORS.len()])).opacity(alpha))
                    .child(word)
                    .into_any_element(),
            );
        }
        all
    }

    /// Nyan Cat's ribbon up to `x`: pieces that step up and down by turns.
    fn ribbon(&self, x: f32) -> AnyElement {
        const PIECE: f32 = 14.0;
        // as tall as the night round it
        let wave = 1.2 * self.k;
        let stripe = (self.h - wave) / 6.0;
        // it starts as round as the bar does
        let r = if self.on_edge { 0.0 } else { self.h / 2.0 };
        let flap = self.step(5.0);
        self.strip(0.0, x, stripe * 6.0 + wave).child(canvas(|_, _, _| {}, move |b, _, window, _| {
            let w = f32::from(b.size.width);
            for i in 0..(w / PIECE).ceil() as usize {
                // counted from the cat, so the ribbon follows it instead of flickering
                let right = w - i as f32 * PIECE;
                let left = (right - PIECE).max(0.0);
                let up = if (i + flap) % 2 == 0 { 0.0 } else { wave };
                for (n, color) in RAINBOW.into_iter().enumerate() {
                    let y = up + (n as f32 + 0.5) * stripe - r;
                    let left = left.max(r - (r * r - y * y).max(0.0).sqrt()).min(right);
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
            .top(px((self.h - FIGURE_H * self.k) / 2.0 - (lift * self.k).max(self.edge(FIGURE_H * self.k))))
            .w(px(w * self.k))
            .h(px(FIGURE_H * self.k))
            .into_any_element()
    }
}

impl Bar {
    /// How far something `tall` has to move up to stay whole.
    fn edge(&self, tall: f32) -> f32 {
        if self.on_edge { (tall - self.h) / 2.0 } else { 0.0 }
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
        BarStyle::Light(Shine::Fire) => 26.0 * k,
        BarStyle::Light(_) => 7.0,
        BarStyle::Duck => 25.0 * k,
        BarStyle::Custom | BarStyle::Meme(_) => PICTURE_H * k / 2.0 + picture_lift(k),
        BarStyle::Dachshund => 18.0 * k + (k - 1.0).max(0.0) * 10.0,
        _ => 18.0 * k,
    }
}

/// How large the bar is in a small player `w` px wide, next to the one under a video:
/// it, its light and its figure cover less there.
pub(crate) fn small(w: f32) -> f32 {
    (w / 850.0).clamp(0.55, 1.0)
}

/// The bar's height, `percent` of normal, at rest and with the pointer on it. One that
/// glows needs some body for its round end to show, a scene a little more.
pub(crate) fn thickness(style: BarStyle, percent: f32, active: bool) -> f32 {
    let (rest, over) = match style {
        BarStyle::Light(_) | BarStyle::Custom => (5.0, 7.5),
        BarStyle::Meme(_) if meme_name(style).to_lowercase().contains("nyan") => (13.0, 16.0),
        BarStyle::Meme(_) => (6.5, 9.5),
        _ => (3.0, 5.0),
    };
    percent / 100.0 * if active { over } else { rest }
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
    let x = bar.x();
    let k = bar.k;
    let (trail, figure) = match style {
        BarStyle::Classic => return None,
        BarStyle::Light(shine) => (bar_scene::shining(&bar, shine, light_colors(shine, bar.light.colors, bar.accent)), vec![]),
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
            let name = meme_name(style);
            let known = theme(name);
            let nyan = known.is_some_and(|t| t.scene == Scene::Ribbon);
            // others leave a light in their own colours
            let look = known.or(own.map(|[light, dark]| theme_of(dark, light, Scene::Light(Shine::Trail), Ahead::Nothing, STARS)));
            // Nyan Cat flies in the middle of its ribbon, the others stand on the bar
            let lift = if nyan { (h / 2.0 - 22.0).max(0.0) } else { picture_lift(k) }.max(bar.edge(h));
            let trail = match look.filter(|_| bar.tinted) {
                Some(look) => {
                    let mut trail = bar_scene::ahead(&bar, look.ahead, w);
                    if nyan {
                        trail.push(bar.ribbon(x - w * 0.2));
                    } else {
                        trail.extend(bar_scene::scene(&bar, look.scene, look.colors));
                    }
                    trail
                }
                None => bar.band(x, bar.accent, bar.accent),
            };
            let fx = look.map_or(STARS, |look| look.fx);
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
pub(crate) const CUSTOM_LIMIT: u64 = 20 << 20;

pub(crate) fn custom_path() -> PathBuf {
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
    let mut all = take(&mut PICTURES.lock().list, |s| s != used);
    all.extend(bar_light::forget(0));
    all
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
    PICTURES.lock().reading || bar_light::working()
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
    use super::{BarStyle, DRAWINGS, MIXES, STYLES, THEMES, Shine, drawing, frame_at, has_figure, light_colors, read_frames, read_memes, colors_of, theme};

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
        assert_eq!(theme("Banana Cat").unwrap().colors, [0xFFF07A, 0xF5B400]);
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
    fn every_known_meme_has_a_scene_of_its_own() {
        for (i, (name, theme)) in THEMES.iter().enumerate() {
            // the shared ones differ in their colours
            assert!(THEMES[..i].iter().all(|(_, other)| other.scene != theme.scene || matches!(theme.scene, super::Scene::Dance | super::Scene::Light(_)) && other.colors != theme.colors), "{name}");
        }
    }

    #[test]
    fn a_glowing_bar_takes_the_chosen_colours_or_the_accent() {
        let red = gpui_kit::Hsla::from(gpui_kit::rgb(0xFF0033));
        assert_eq!(light_colors(Shine::Trail, None, red), [0xFF0033; 3]);
        assert_eq!(light_colors(Shine::Neon, Some(MIXES[0].2), red), MIXES[0].2);
        let flow = light_colors(Shine::Flow, None, red);
        assert!(flow[0] == 0xFF0033 && flow[1] != flow[0] && flow[2] != flow[1]);
        assert_eq!(light_colors(Shine::Fire, None, red), [0xFFE680, 0xFF751A, 0xBF1703]);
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
