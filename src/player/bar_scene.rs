//! What the played part of a styled seek bar is made of: the glowing bars (light trail,
//! flowing colours, neon, wave, fire) and a little scene for each well-known meme.
//! Everything is drawn from quads, shadows and a few paths at the video's own time.
use super::bar_light::{self, Key, Kind, Lamp, Piece, channels, hash, smooth};
use super::bar_style::{Bar, to_rgb};
use gpui_kit::*;
use std::f32::consts::{PI, TAU};

/// How a glowing bar shines.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Shine {
    /// a white-hot end that pulls a cone of light behind it
    Trail,
    Flow,
    Neon,
    Wave,
    Fire,
    /// the still light below a meme's scene
    Under,
}

/// What the played part of a meme's bar looks like.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Scene {
    Light(Shine),
    /// Nyan Cat's rainbow
    Ribbon,
    /// sweets that swell and pop
    Beads,
    /// two strands that wind round each other
    Helix,
    /// the bars of an equalizer; the second kind stands on both sides
    Dance,
    Beat,
    /// rising water, in the rain
    Flood,
    /// something thick that drips
    Cheese,
    Slime,
    Banana,
    /// a sound that travels back from the figure
    Voice,
    Piano,
    Stripes,
    Paws,
    Tiles,
    Bolts,
    Jelly,
    Hoops,
    Rails,
    Swell,
    Log,
    Eyes,
    Road,
    Hill,
    Tasks,
    Strings,
    /// a line drawn by hand
    Scribble,
}

/// What waits on the part that hasn't played yet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ahead {
    Nothing,
    Stars,
    Pellets(u32),
    Rings,
    Coins,
    Treats(&'static str),
}

impl Scene {
    /// Whether the plain bar would show through, so it is left out under the played part.
    pub(crate) fn hollow(self) -> bool {
        matches!(self, Scene::Helix | Scene::Hoops | Scene::Rails | Scene::Swell | Scene::Strings | Scene::Scribble | Scene::Light(Shine::Wave))
    }

    /// How bright the light below it is, how much of its height that light starts from,
    /// and how far it hangs below the middle of the bar (for a figure of size 1).
    fn look(self) -> (f32, f32, f32) {
        match self {
            Scene::Light(Shine::Wave) => (0.0, 0.0, 5.0),
            Scene::Light(_) | Scene::Ribbon => (0.0, 0.0, 0.0),
            Scene::Beads => (0.8, 0.0, 6.0),
            Scene::Helix => (0.5, 0.0, 10.0),
            Scene::Dance => (0.8, 0.0, 0.0),
            Scene::Beat => (0.6, 0.0, 10.0),
            Scene::Flood => (0.5, 0.0, 0.0),
            Scene::Cheese | Scene::Slime | Scene::Banana => (0.6, 0.0, 10.0),
            Scene::Voice => (0.5, 0.0, 13.0),
            Scene::Piano => (0.5, 5.0, 9.0),
            Scene::Stripes => (0.5, 2.0, 5.0),
            Scene::Paws => (0.4, 0.0, 10.0),
            Scene::Tiles => (0.7, 4.0, 7.5),
            Scene::Bolts => (1.2, 2.0, 9.0),
            Scene::Jelly => (0.5, 0.0, 6.5),
            Scene::Hoops => (0.4, 0.0, 9.0),
            Scene::Rails => (0.5, 0.0, 9.0),
            Scene::Swell => (0.4, 0.0, 8.0),
            Scene::Log => (0.5, 2.0, 7.0),
            Scene::Eyes => (0.5, 0.0, 5.0),
            Scene::Road => (0.6, 4.0, 9.0),
            Scene::Hill => (0.3, 0.0, 12.0),
            Scene::Tasks => (0.3, 0.0, 8.5),
            Scene::Strings => (0.3, 0.0, 9.0),
            Scene::Scribble => (0.3, 0.0, 4.0),
        }
    }

    pub(crate) fn hangs(self) -> f32 {
        self.look().2
    }
}

/// What fire looks like by itself, from its tips to its root.
pub(crate) const FIRE: [u32; 3] = [0xFFE680, 0xFF751A, 0xBF1703];

pub(crate) fn mix(a: u32, b: u32, t: f32) -> Hsla {
    let (a, b, t) = (channels(a), channels(b), t.clamp(0.0, 1.0));
    let v = |i: usize| a[i] + (b[i] - a[i]) * t;
    Rgba { r: v(0), g: v(1), b: v(2), a: 1.0 }.into()
}

/// `t` from 0 to 1 through three colours.
fn run([a, b, c]: [u32; 3], t: f32) -> Hsla {
    if t < 0.5 { mix(a, b, t * 2.0) } else { mix(b, c, t * 2.0 - 1.0) }
}

/// Round and round through three colours.
fn ramp([a, b, c]: [u32; 3], t: f32) -> Hsla {
    let t = t.rem_euclid(1.0) * 3.0;
    let s = smooth(0.0, 1.0, t.fract());
    match t as u32 {
        0 => mix(a, b, s),
        1 => mix(b, c, s),
        _ => mix(c, a, s),
    }
}

fn whiter(c: Hsla, t: f32) -> Hsla {
    let c = Rgba::from(c);
    let v = |v: f32| v + (1.0 - v) * t.clamp(0.0, 1.0);
    Rgba { r: v(c.r), g: v(c.g), b: v(c.b), a: c.a }.into()
}

fn white(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}

fn black(a: f32) -> Hsla {
    hsla(0., 0., 0., a)
}

fn solid(c: u32) -> Hsla {
    rgb(c).into()
}

fn across(a: Hsla, b: Hsla) -> Background {
    linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.))
}

fn down(a: Hsla, b: Hsla) -> Background {
    linear_gradient(180., linear_color_stop(a, 0.), linear_color_stop(b, 1.))
}

/// Draws on the bar: x from its left end, y down from its middle, in px.
struct Pen<'a> {
    window: &'a mut Window,
    x: f32,
    y: f32,
    /// everything is this much larger on the screen
    zoom: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(px(self.x + x * self.zoom), px(self.y + y * self.zoom))
    }

    fn area(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(self.at(x, y), size(px(w.max(0.0) * self.zoom), px(h.max(0.0) * self.zoom)))
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, round: f32, color: impl Into<Background>) {
        if w > 0.0 && h > 0.0 {
            let area = self.area(x, y, w, h);
            self.window.paint_quad(fill(area, color).corner_radii(px(round.min(w / 2.0).min(h / 2.0) * self.zoom)));
        }
    }

    /// A strip in the middle of the bar.
    fn band(&mut self, from: f32, to: f32, h: f32, color: impl Into<Background>) {
        self.rect(from, -h / 2.0, to - from, h, 0.0, color);
    }

    /// The bar from `from` to `to` in `n` pieces, each from one colour to the next.
    /// `round` tells which of its two ends are round.
    fn pieces(&mut self, from: f32, to: f32, h: f32, n: usize, round: (bool, bool), color: impl Fn(f32) -> Hsla) {
        let at = |i: usize| from + (to - from) * i as f32 / n as f32;
        for i in 0..n {
            // a hair of overlap hides the seams
            let (a, b) = (at(i), at(i + 1) + if i + 1 < n { 0.5 } else { 0.0 });
            self.piece((a, -h / 2.0, b - a, h), h / 2.0, [i == 0 && round.0, i + 1 == n && round.1, i + 1 == n && round.1, i == 0 && round.0], across(color(at(i)), color(at(i + 1))));
        }
    }

    /// A rectangle with some of its corners round: top left, then clockwise.
    fn piece(&mut self, (x, y, w, h): (f32, f32, f32, f32), r: f32, corners: [bool; 4], color: impl Into<Background>) {
        if w > 0.0 && h > 0.0 {
            let area = self.area(x, y, w, h);
            let [top_left, top_right, bottom_right, bottom_left] = corners.map(|c| if c { px(r.min(w).min(h) * self.zoom) } else { px(0.0) });
            self.window.paint_quad(fill(area, color).corner_radii(Corners { top_left, top_right, bottom_right, bottom_left }));
        }
    }

    fn oval(&mut self, x: f32, y: f32, rx: f32, ry: f32, color: Hsla) {
        self.rect(x - rx, y - ry, rx * 2.0, ry * 2.0, rx.min(ry), color);
    }

    fn dot(&mut self, x: f32, y: f32, r: f32, color: Hsla) {
        self.oval(x, y, r, r, color);
    }

    fn ring(&mut self, x: f32, y: f32, rx: f32, ry: f32, line: f32, color: Hsla) {
        let area = self.area(x - rx, y - ry, rx * 2.0, ry * 2.0);
        self.window.paint_quad(quad(area, px(rx.min(ry) * self.zoom), transparent_black(), px(line.min(rx) * self.zoom), color, BorderStyle::Solid));
    }

    /// Light round a strip in the middle of the bar, that fades within about `reach` px.
    fn glow(&mut self, from: f32, to: f32, h: f32, reach: f32, color: Hsla) {
        if to > from {
            // a thin strip would lose nearly all its light in the blur, so what is
            // blurred is taller than the strip itself
            let tall = h + reach * 0.7;
            let area = self.area(from, -tall / 2.0, to - from, tall);
            self.window.paint_drop_shadows(area, Corners::all(px(0.0)), &[BoxShadow { color, offset: point(px(0.), px(0.)), blur_radius: px(reach * 0.42 * self.zoom), spread_radius: px(0.), inset: false }]);
        }
    }

    fn line(&mut self, points: impl IntoIterator<Item = (f32, f32)>, width: f32, color: impl Into<Background>) {
        let mut path = PathBuilder::stroke(px(width * self.zoom));
        for (i, (x, y)) in points.into_iter().enumerate() {
            let at = self.at(x, y);
            if i == 0 { path.move_to(at) } else { path.line_to(at) }
        }
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    /// Everything from the curve `top` down to `floor`.
    fn body(&mut self, from: f32, to: f32, floor: f32, top: impl Fn(f32) -> f32, color: impl Into<Background>) {
        if to - from < 1.0 {
            return;
        }
        let mut path = PathBuilder::fill();
        path.move_to(self.at(from, floor));
        let n = steps(to - from, 5.0);
        for i in 0..=n {
            let x = from + (to - from) * i as f32 / n as f32;
            path.line_to(self.at(x, top(x)));
        }
        path.line_to(self.at(to, floor));
        path.close();
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }
}

/// How many pieces of about `step` px make `length`: never so many that a wide window
/// has to work for it.
fn steps(length: f32, step: f32) -> usize {
    ((length / step).ceil() as usize).clamp(1, 260)
}

fn stage(paint: impl FnOnce(&mut Pen, &mut App) + 'static) -> Canvas<()> {
    stage_at(1.0, paint)
}

fn stage_at(zoom: f32, paint: impl FnOnce(&mut Pen, &mut App) + 'static) -> Canvas<()> {
    canvas(|_, _, _| {}, move |b, _, window, cx| {
        let mut pen = Pen { window, x: b.origin.x.into(), y: f32::from(b.origin.y) + f32::from(b.size.height) / 2.0, zoom };
        paint(&mut pen, cx);
    })
    .absolute()
    .size_full()
}

/// The time the drawings go by: small enough for f32, and still without effects.
fn clock(bar: &Bar) -> f32 {
    if bar.effects { bar.time.rem_euclid(3600.0) as f32 } else { 0.4 }
}

/// The picture a flame's loop shows at `time`.
fn loop_frame(kind: Kind, time: f64) -> usize {
    let (.., n, secs) = kind.loop_of();
    ((time / secs).rem_euclid(1.0) * n as f64) as usize % n
}

/// The light a bar shows now. It belongs to the bar's place in the window, so its
/// pictures are freed with it.
#[derive(Default)]
struct Shown {
    lamp: Option<Lamp>,
    pieces: Vec<Piece>,
}

/// Paints the light of `lamp`, working it out again when it changed.
fn light_up(p: &mut Pen, lamp: Lamp, cx: &mut App) {
    // 30 pictures a second do, and a quarter of a px can't be told apart
    let lamp = Lamp { time: (lamp.time * 30.0).floor() / 30.0, x: (lamp.x * 4.0).round() / 4.0, ..lamp };
    let shown = p.window.use_keyed_state("bar-light", cx, |_, cx| {
        cx.on_release(|shown: &mut Shown, cx| {
            for piece in shown.pieces.drain(..) {
                cx.drop_image(piece.picture, None);
            }
        })
        .detach();
        Shown::default()
    });
    if shown.read(cx).lamp != Some(lamp) {
        let old = shown.update(cx, |shown, _| {
            shown.lamp = Some(lamp);
            std::mem::replace(&mut shown.pieces, lamp.pieces())
        });
        for piece in old {
            cx.drop_image(piece.picture, Some(p.window));
        }
    }
    let (up, down) = lamp.reach();
    let scale = p.window.scale_factor();
    let whole_px = |v: Pixels| px((f32::from(v) * scale).round() / scale);
    for piece in &shown.read(cx).pieces {
        let tall = (up + down) as f32;
        let whole = p.area(piece.from - piece.step, -(up as f32), piece.to - piece.from + piece.step * 2.0, tall);
        let mut seen = p.area(piece.from, -(up as f32), piece.to - piece.from, tall);
        // they meet on a whole pixel, or a line shows between them
        let (from, to) = (whole_px(seen.left()), whole_px(seen.right()));
        seen.origin.x = from;
        seen.size.width = to - from;
        let _ = if bar_light::ADDS {
            p.window.paint_light(seen, whole, piece.picture.clone())
        } else {
            p.window.paint_image(seen, whole, Corners::default(), piece.picture.clone(), 0, false)
        };
    }
}

/// A glowing bar in `colors`, the first at the end of the played part.
pub(crate) fn shining(bar: &Bar, shine: Shine, colors: [u32; 3]) -> Vec<AnyElement> {
    let z = bar.zoom;
    let (x, w, h, t) = (bar.x() / z, bar.w / z, bar.h / z, clock(bar));
    let len = bar.light.length;
    let [head, mid, tail] = colors;
    let lamp = Lamp {
        shine,
        x,
        w,
        half: h / 2.0,
        time: t,
        // as bright as Cone is out of the box
        power: bar.light.power * if bar.effects { 0.8 } else { 0.35 },
        length: len,
        moving: bar.effects,
        open: bar.on_edge,
        wave: 2.6 + h * 0.2,
        colors,
        bloom: bar.bloom,
        touch: bar.touch,
    };
    let start = !bar.on_edge;
    let paint: Box<dyn FnOnce(&mut Pen, &mut App)> = match shine {
        Shine::Under => Box::new(move |p, cx| light_up(p, lamp, cx)),
        Shine::Trail => Box::new(move |p, cx| {
            // white-hot at the end
            let color = move |at: f32| {
                let d = (x - at).max(0.0);
                let core = (-((d - 3.0).max(0.0) / (34.0 * len)).powf(1.6)).exp();
                whiter(whiter(run([tail, mid, head], at / x.max(1.0)), 0.07), core.max((-d / (52.0 * len)).exp() * 0.72))
            };
            let near = (260.0 * len).min(x);
            if x > near {
                p.pieces(0.0, x - near + 0.5, h, steps(x - near, 160.0), (start, false), color);
            }
            p.pieces(x - near, x, h, steps(near, 9.0), (start && x <= near, true), color);
            light_up(p, lamp, cx);
        }),
        Shine::Flow => Box::new(move |p, cx| {
            let color = move |at: f32| whiter(ramp(colors, at / w * 1.6 - t * 0.055), 0.3 * (-(x - at).max(0.0) / (52.0 * len)).exp());
            p.pieces(0.0, x, h, steps(x, 20.0), (start, true), color);
            light_up(p, lamp, cx);
        }),
        Shine::Neon => Box::new(move |p, cx| {
            // the tube: white inside, its colour towards the edges
            let color = move |at: f32| run([tail, mid, head], at / x.max(1.0));
            let n = if tail == head { 1 } else { steps(x, 40.0) };
            let at = |i: usize| x * i as f32 / n as f32;
            for i in 0..n {
                let (l, c) = (at(i + 1) - at(i) + if i + 1 < n { 0.5 } else { 0.0 }, color((at(i) + at(i + 1)) / 2.0));
                let (first, last) = (i == 0 && start, i + 1 == n);
                p.piece((at(i), -h / 2.0, l, h / 2.0), h / 2.0, [first, last, false, false], down(whiter(c, 0.1), whiter(c, 0.95)));
                p.piece((at(i), 0.0, l, h / 2.0), h / 2.0, [false, false, last, first], down(whiter(c, 0.95), whiter(c, 0.1)));
            }
            light_up(p, lamp, cx);
        }),
        Shine::Wave => Box::new(move |p, cx| {
            let n = ((x / 3.0) as usize).clamp(1, 480);
            let points = (0..=n).map(move |i| x * i as f32 / n as f32).map(move |at| (at, lamp.wave_at(at)));
            let thick = (h * 0.8).clamp(2.4, 5.2);
            p.line(points, thick, across(solid(tail), solid(head)));
            if start {
                p.dot(0.0, 0.0, thick / 2.0, solid(tail));
            }
            light_up(p, lamp, cx);
            let tall = 16.0 + h * 0.8;
            p.rect(x - 2.0, -tall / 2.0, 4.0, tall, 2.0, whiter(solid(head), 0.75));
        }),
        Shine::Fire => {
            let k = 0.8 + h / 25.0;
            let power = lamp.power;
            Box::new(move |p, cx| {
                p.pieces(0.0, x, h, 1, (start, true), |at| if at > 0.0 { mix(mid, head, 0.5) } else { mix(tail, mid, 0.5) });
                light_up(p, lamp, cx);
                let lit = |kind| bar_light::light(Key { kind, colors: [tail, mid, head] });
                if let (Some(flames), Some(embers)) = (lit(Kind::Flames), lit(Kind::Embers)) {
                    let mut put = |kind: Kind, picture, right: f32| {
                        let (fw, fh, ..) = kind.loop_of();
                        let (fw, fh) = (fw as f32 * k, fh as f32 * k);
                        let spare = bar_light::SPARE as f32 * k;
                        let (long, after) = if kind == Kind::Flames { (fw - spare, 0.0) } else { (fw - spare * 2.0, spare) };
                        let whole = p.area(right + after - fw, h * 0.3 - fh, fw, fh);
                        let left = (right - long).max(0.0);
                        let mut seen = p.area(left, h * 0.3 - fh, right - left, fh);
                        // they meet on a whole pixel, or a line shows between them
                        let scale = p.window.scale_factor();
                        let whole_px = |v: Pixels| px((f32::from(v) * scale).round() / scale);
                        let (from, to) = (whole_px(seen.left()), whole_px(seen.right()));
                        seen.origin.x = from;
                        seen.size.width = to - from;
                        let frame = loop_frame(kind, t as f64);
                        let _ = p.window.paint_image(seen, whole, Corners::default(), picture, frame, false);
                        right - long
                    };
                    let mut right = put(Kind::Flames, flames, x);
                    while right > 0.5 {
                        right = put(Kind::Embers, embers.clone(), right);
                    }
                }
                for old in bar_light::forget_old() {
                    cx.drop_image(old, Some(p.window));
                }
                if power > 0.4 {
                    // sparks
                    for i in 0..7 {
                        let life = t * (0.7 + 0.5 * hash(i)) + hash(i + 40);
                        let (age, n) = (life.fract(), life as i32 * 13 + i);
                        let (sx, sy) = (x - hash(n) * 110.0 * k - age * 30.0, -(6.0 + age * 34.0) * k + (age * 9.0 + i as f32).sin() * 3.0);
                        if sx > 2.0 {
                            p.dot(sx, sy, (1.3 - age * 0.7) * k, solid(head).opacity((1.0 - age) * smooth(0.0, 0.1, age)));
                        }
                    }
                }
            })
        }
    };
    vec![stage_at(z, paint).into_any_element()]
}

const PARTY: [u32; 6] = [0xFF4F87, 0xFFC93C, 0x3DDC97, 0x38B6FF, 0xA66CFF, 0xFF7A3D];
const GRASS: u32 = 0x3BD23D;

/// The scene of a meme up to the figure at `bar.x()`, in its colours from the start of
/// the bar to the figure.
pub(crate) fn scene(bar: &Bar, scene: Scene, [from, to]: [u32; 2]) -> Vec<AnyElement> {
    let (x, w, h, k, t) = (bar.x(), bar.w, bar.h, bar.k, clock(bar));
    let effects = bar.effects;
    if let Scene::Light(shine) = scene {
        return shining(bar, shine, match shine {
            Shine::Flow => [from, to, to_rgb(mix(from, to, 0.5))],
            Shine::Fire => FIRE,
            _ => [to, to, from],
        });
    }
    let shade = move |at: f32| mix(from, to, at / x.max(1.0));
    let (lit, tall, _) = scene.look();
    let start = !bar.on_edge;
    // it stands still, so it is only worked out when the bar moves on
    let lamp = Lamp {
        shine: Shine::Under,
        x,
        w,
        half: h / 2.0,
        time: 0.0,
        power: lit * bar.light.power * if effects { 0.8 } else { 0.35 },
        length: 1.0,
        moving: false,
        open: bar.on_edge,
        wave: tall * k,
        colors: [to, to_rgb(mix(from, to, 0.5)), from],
        bloom: 1.0,
        touch: Default::default(),
    };
    let mut all = vec![stage(move |p, cx| {
        light_up(p, lamp, cx);
        // these are drawn on the bar itself
        if matches!(scene, Scene::Voice | Scene::Paws | Scene::Eyes | Scene::Bolts | Scene::Beat | Scene::Beads) {
            p.pieces(0.0, x, h, 1, (start, true), shade);
        }
        match scene {
            Scene::Light(_) | Scene::Ribbon => {}
            Scene::Scribble => {
                // redrawn a few times a second by an unsteady hand
                let pass = (t * 7.0).floor();
                let at = move |i: usize, n: usize| x * i as f32 / n as f32;
                let y = move |at: f32| (bar_light::waver(at / 9.0, pass * 3.7) - 0.5) * h * 1.5;
                let n = steps(x, 5.0);
                p.line((0..=n).map(|i| (at(i, n), y(at(i, n)))), h, across(solid(from), solid(to)));
                if start {
                    p.dot(0.0, y(0.0), h / 2.0, solid(from));
                }
            }
            Scene::Beads => {
                let gap = 13.0 * k;
                for i in 0..steps(x, gap) {
                    let at = i as f32 * gap + gap / 2.0;
                    let d = x - at;
                    if d < 0.0 { break }
                    // a swallow that runs back from the mouth
                    let swell = ((t * 7.0 - d * 0.045 / k).sin()).max(0.0).powi(5) * (0.35 + 0.65 * (-d / 260.0).exp());
                    let r = (h * 0.42 + 1.4 * k) * (1.0 + swell * 0.8);
                    p.dot(at, 0.0, r + 1.0, white(0.9));
                    p.dot(at, 0.0, r, if i % 2 == 0 { solid(to) } else { solid(from) });
                    p.dot(at - r * 0.3, -r * 0.35, r * 0.25, white(0.9));
                }
            }
            Scene::Helix => {
                let (tall, gap) = (7.5 * k, 4.5 * k.max(0.8));
                let n = steps(x, gap);
                let gap = x / n as f32;
                let turn = |i: usize, side: f32| (x - i as f32 * gap) * 0.1 / k + t * 9.0 + side * PI;
                let colors = [solid(from), solid(to)];
                for front in [false, true] {
                    if front {
                        for i in (0..n).step_by(4) {
                            let y = turn(i, 0.0).sin() * tall;
                            p.rect(i as f32 * gap - 0.6, -y.abs(), 1.2, y.abs() * 2.0, 0.0, white(0.35));
                        }
                    }
                    for i in 0..n {
                        for side in 0..2 {
                            let a = turn(i, side as f32);
                            let near = a.cos();
                            if (near > 0.0) == front {
                                p.dot(i as f32 * gap, a.sin() * tall, (1.7 + 0.8 * near) * k + h * 0.08, whiter(colors[side], (near * 0.35).max(0.0)).opacity(0.7 + 0.3 * near));
                            }
                        }
                    }
                }
            }
            Scene::Dance | Scene::Beat => {
                let n = steps(x, 5.5 * k);
                let gap = x / n as f32;
                let beat = 0.45 + 0.55 * (1.0 - (t * 2.1).fract()).powi(2);
                for i in 0..n {
                    let at = i as f32 * gap;
                    let own = ((t * (3.0 + 4.0 * hash(i as i32)) + hash(i as i32 + 99) * TAU).sin() * 0.5 + 0.5) * beat;
                    let high = (2.5 + 15.0 * own * (0.6 + 0.4 * (-(x - at) / 220.0).exp())) * k;
                    let bar_w = gap * 0.62;
                    if scene == Scene::Dance {
                        let c = hsla((at / w * 2.2 - t * 0.12).rem_euclid(1.0), 0.95, 0.62, 1.0);
                        p.rect(at, -h / 2.0 - high, bar_w, high, 1.5, down(whiter(c, 0.45), c));
                        p.rect(at, -h / 2.0, gap + 0.5, h, 0.0, c);
                    } else {
                        let c = shade(at);
                        p.rect(at, -h / 2.0 - high * 0.75, bar_w, high * 1.5 + h, 1.5, down(whiter(c, 0.35), c));
                    }
                }
                if scene == Scene::Beat {
                    p.pieces(0.0, x, h * 0.7, 1, (start, true), |at| whiter(shade(at), 0.4 * at / x.max(1.0)));
                }
            }
            Scene::Flood => {
                // it stands highest where the tears fall
                let level = move |at: f32| h / 2.0 + (4.0 + 9.0 * (-(x - at) / 130.0).exp()) * k * smooth(0.0, 30.0, at + 6.0);
                if effects {
                    for i in 0..steps(x, 24.0).min(60) as i32 {
                        let life = t * (1.6 + hash(i)) + hash(i + 77);
                        let (at, age) = (hash(life as i32 * 7 + i * 3) * x, life.fract());
                        let end = -level(at) + h / 2.0;
                        let y = end - (1.0 - age) * 24.0 * k;
                        p.rect(at, y - 6.0 * k, 1.2, 6.0 * k, 0.6, solid(from).opacity(0.65 * smooth(0.0, 0.3, age)));
                        if age > 0.85 {
                            p.ring(at, end + 1.0, 4.0 * k, 1.5 * k, 1.0, white(0.6));
                        }
                    }
                }
                let wave = move |shift: f32, less: f32| move |at: f32| h / 2.0 - level(at) + less + ((x - at) * 0.17 / k + t * 4.0 + shift).sin() * 1.5 * k;
                p.body(0.0, x, h / 2.0, wave(1.8, -1.5 * k), solid(from).opacity(0.75));
                p.body(0.0, x, h / 2.0, wave(0.0, 1.0), down(mix(to, 0xFFFFFF, 0.12), solid(to)));
            }
            Scene::Cheese | Scene::Slime | Scene::Banana => {
                let top = h / 2.0 + 1.5 * k;
                let bumpy = scene != Scene::Banana;
                let skin = move |at: f32| -top - if bumpy { ((at * 0.09 / k + t * 0.9).sin() + (at * 0.041 / k - t * 0.6).sin()) * 1.1 * k } else { 0.0 };
                // drips grow, hang and draw back in
                let gap = 15.0 * k;
                for i in 0..steps(x, gap) {
                    let own = hash(i as i32 * 3 + 5);
                    let at = i as f32 * gap + own * 8.0 * k;
                    let wide = (3.5 + 3.0 * hash(i as i32 + 50)) * k;
                    let room = smooth(0.0, 26.0 * k, x - at - wide);
                    let long = (1.5 + 8.5 * own * (0.65 + 0.35 * (t * (0.5 + own * 0.6) + own * 20.0).sin())) * k * room;
                    p.rect(at, -h / 4.0, wide, h * 0.75 + long, wide / 2.0, solid(to));
                    p.dot(at + wide / 2.0, h / 2.0 + long - wide * 0.45, wide * 0.55, solid(to));
                }
                p.body(0.0, x, h / 2.0, skin, down(solid(from), solid(to)));
                p.line((0..=steps(x, 7.0)).map(|i| i as f32 * x / steps(x, 7.0) as f32).map(|at| (at, skin(at) + 1.6)), 1.2, white(0.5));
                for i in 0..steps(x, 23.0 * k) {
                    let own = hash(i as i32 + 200);
                    let at = i as f32 * 23.0 * k + own * 12.0 * k;
                    if at > x - 8.0 { break }
                    if scene == Scene::Cheese {
                        // holes
                        p.oval(at, (own - 0.5) * h * 0.4, (1.3 + own * 1.4) * k, (1.0 + own) * k, mix(to, 0x7A3E00, 0.45));
                    } else if scene == Scene::Slime {
                        // blisters that rise and burst
                        let age = (t * (0.35 + own * 0.3) + own * 9.0).fract();
                        let r = (1.5 + age * 3.6) * k;
                        p.dot(at, skin(at) - r * 0.4, r, mix(from, to, 0.35).opacity(1.0 - smooth(0.9, 1.0, age)));
                        p.dot(at - r * 0.3, skin(at) - r * 0.8, r * 0.25, white(0.8 * (1.0 - smooth(0.9, 1.0, age))));
                    } else {
                        // the brown spots of a ripe one
                        p.oval(at, (own - 0.5) * h * 0.5, (1.0 + own * 2.4) * k, 0.8 * k, solid(0x8A5A12).opacity(0.75));
                    }
                }
            }
            Scene::Voice => {
                let n = steps(x, 4.0 * k);
                let gap = x / n as f32;
                for i in 0..n {
                    let d = x - i as f32 * gap;
                    // "huh?", over and over
                    let there = (d - t * 150.0).rem_euclid(300.0) - 60.0;
                    let loud = (-(there / 34.0).powi(2)).exp() + 0.6 * (-((there - 95.0) / 20.0).powi(2)).exp();
                    let high = (1.5 + 13.0 * loud * (0.35 + 0.65 * (d * 0.9).sin().abs()) * (0.45 + 0.55 * (-d / 500.0).exp())) * k;
                    p.rect(i as f32 * gap, -high, gap * 0.6, high * 2.0, 1.5, whiter(shade(i as f32 * gap), loud * 0.3));
                }
            }
            Scene::Piano => {
                let n = steps(x, 9.0 * k);
                let key = (9.0 * k).max(x / n as f32);
                let tall = 14.0 * k + h * 0.3;
                p.rect(0.0, -tall / 2.0 - 1.0, x, tall + 2.0, 0.0, solid(0x17171C));
                let last = (x / key) as i32;
                // both paws play near the cat
                let beat = (t * 5.0) as i32;
                let paws = [last - 1 - (hash(beat) * 5.0) as i32, last - 6 - (hash(beat + 500) * 9.0) as i32];
                let fresh = 1.0 - (t * 5.0).fract();
                for i in 0..=last {
                    let at = i as f32 * key;
                    let hit = paws.contains(&i);
                    // older notes keep a tint for a while
                    let past = (1..5).find(|b| [last - 1 - (hash(beat - b) * 5.0) as i32, last - 6 - (hash(beat - b + 500) * 9.0) as i32].contains(&i)).map_or(0.0, |b| 0.45 - 0.1 * b as f32);
                    let tint = if hit { 1.0 } else { past };
                    let c = mix(0xFFFFFF, PARTY[(i.rem_euclid(6)) as usize], tint);
                    let drop = if hit { 1.5 * k * fresh } else { 0.0 };
                    p.rect(at + 0.5, -tall / 2.0 + drop, (key - 1.0).min(x - at - 0.5), tall, 1.5, down(c, mix(0xDDE0EA, PARTY[(i.rem_euclid(6)) as usize], tint)));
                }
                for i in 1..=last {
                    if [1, 2, 4, 5, 6].contains(&(i % 7)) {
                        p.rect(i as f32 * key - key * 0.3, -tall / 2.0 - 1.0, key * 0.6, tall * 0.58, 1.5, solid(0x17171C));
                    }
                }
            }
            Scene::Stripes => {
                let tall = h.max(9.0 * k);
                p.rect(0.0, -tall / 2.0, x, tall, tall / 2.0, down(mix(to, 0xFFFFFF, 0.15), solid(to)));
                // slanted stripes that run forward, all in one path
                let (wide, r) = (9.0 * k, tall / 2.0);
                let n = steps(x, wide * 2.0) + 1;
                let mut path = PathBuilder::fill();
                for i in 0..=n {
                    let left = (i as f32 - 1.0) * wide * 2.0 + (t * 26.0 * k) % (wide * 2.0);
                    let edge = |v: f32| v.clamp(r * 0.4, (x - r * 0.4).max(r * 0.4));
                    path.move_to(p.at(edge(left), r));
                    path.line_to(p.at(edge(left + tall * 0.8), -r));
                    path.line_to(p.at(edge(left + tall * 0.8 + wide), -r));
                    path.line_to(p.at(edge(left + wide), r));
                    path.close();
                }
                if let Ok(path) = path.build() {
                    p.window.paint_path(path, solid(from).opacity(0.85));
                }
                p.rect(r, -tall / 2.0 + 1.0, x - r * 2.0, tall * 0.25, 1.0, white(0.4));
            }
            Scene::Paws => {
                let gap = 17.0 * k;
                let n = steps(x, gap);
                let gap = x / n as f32;
                for i in 0..n {
                    let at = i as f32 * gap + 6.0 * k;
                    let d = x - at;
                    if d < 12.0 * k { break }
                    let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                    // a step that has just been set down is still lit
                    let lit = ((t * 3.0 - d / gap * 0.5).sin() * 0.5 + 0.5).powi(6);
                    let c = mix(0xFFFFFF, to, 0.12).opacity(0.55 + 0.45 * lit.max((-d / 300.0).exp()));
                    let (y, r) = (side * (h * 0.5 + 3.4 * k), (1.0 + lit * 0.35) * k);
                    p.oval(at, y, 2.9 * r, 2.5 * r, c);
                    for (dx, dy) in [(2.2, -3.0), (4.1, -1.1), (4.1, 1.3), (2.2, 3.1)] {
                        p.dot(at + dx * r, y + dy * r, 1.15 * r, c);
                    }
                }
            }
            Scene::Tiles => {
                let tile = 7.5 * k;
                let n = steps(x, tile);
                let wide = x / n as f32;
                let beat = t * 2.6;
                for i in 0..n {
                    for row in 0..2 {
                        let seed = i as i32 * 17 + row * 5 + beat as i32 * 131;
                        let flash = if hash(seed) > 0.45 { 1.0 - beat.fract() * 0.75 } else { 0.18 };
                        let c = PARTY[(hash(seed + 7) * 5.99) as usize];
                        p.rect(i as f32 * wide, (row as f32 - 1.0) * tile, wide - 1.0, tile - 1.0, 1.0, mix(0x1B1530, c, flash));
                    }
                }
            }
            Scene::Bolts => {
                p.band(0.0, x, h * 0.4, across(solid(to).opacity(0.2), white(0.9)));
                // new every moment, wilder towards the dragon
                for (n, color) in [(0, solid(to)), (1, mix(from, 0xB9A6FF, 0.6))] {
                    let moment = (t * 13.0) as i32 + n * 1000;
                    let gap = 9.0 * k;
                    let count = steps(x, gap) as i32;
                    let y = move |i: i32| if i == 0 || i == count { 0.0 } else { (hash(i * 31 + moment * 57) - 0.5) * 2.0 * (4.0 + 8.0 * (-(count - i) as f32 * gap / 130.0).exp()) * k };
                    let points = move || (0..=count).map(move |i| (i as f32 * x / count as f32, y(i)));
                    p.line(points(), 4.5 * k, color.opacity(0.3));
                    p.line(points(), 1.4 * k, whiter(color, 0.65));
                }
            }
            Scene::Jelly => {
                // bread, peanut butter, jelly
                let thick = h / 2.0 + 3.0 * k;
                p.rect(0.0, 0.0, x, thick, 1.0, solid(0xE8B878));
                p.rect(0.0, thick - 1.5 * k, x, 1.5 * k, 0.0, solid(0xA86A32));
                p.body(0.0, x, 1.0 * k, move |at| -h * 0.25 - 1.0 * k + (at * 0.13 / k + 1.0).sin() * 0.8 * k, solid(from));
                let wobble = move |at: f32| -h / 2.0 - (2.5 + ((x - at) * 0.21 / k + t * 9.0).sin() * 1.7 + (at * 0.07 / k - t * 5.0).sin() * 1.1) * k;
                p.body(0.0, x, -h * 0.1, wobble, down(mix(to, 0xFFFFFF, 0.25), solid(to)));
                for i in 0..steps(x, 19.0 * k) {
                    let at = i as f32 * 19.0 * k + 5.0;
                    if at < x - 8.0 {
                        p.oval(at, wobble(at) + 2.2 * k, 2.6 * k, 0.8 * k, white(0.6));
                    }
                }
            }
            Scene::Hoops => {
                let gap = 15.0 * k;
                let n = steps(x, gap);
                let gap = x / n as f32;
                p.band(0.0, x, 1.5, across(shade(0.0).opacity(0.3), shade(x)));
                for i in 0..n {
                    let at = x - (i as f32 + 0.5) * gap;
                    let c = shade(at);
                    let r = (5.6 + 1.2 * (t * 5.0 - i as f32 * 0.6).sin()) * k + h * 0.15;
                    p.ring(at, 0.0, r, r, 1.7 * k, c);
                    // he goes round and round
                    let a = t * 5.5 - i as f32 * 0.7;
                    p.dot(at + a.cos() * r, a.sin() * r, 2.2 * k, whiter(c, 0.7));
                    p.dot(at - a.cos() * r * 0.4, -a.sin() * r * 0.4, 1.1 * k, c);
                }
            }
            Scene::Rails => {
                let (up, gap) = (5.5 * k + h * 0.2, 13.0 * k);
                let shift = (t * 60.0 * k) % gap;
                p.rect(0.0, -up, x, up * 2.0, 0.0, solid(0x140A2E).opacity(0.7));
                p.rect(0.0, -up, x, up * 2.0, 0.0, down(solid(from).opacity(0.38), solid(to).opacity(0.3)));
                for i in 0..steps(x, gap) + 1 {
                    let at = x - i as f32 * gap - shift;
                    if at > 0.0 {
                        p.rect(at, -up, 1.4, up * 2.0, 0.0, down(solid(from), solid(to)).opacity(0.8));
                    }
                }
                for (y, c) in [(-up, from), (up, to)] {
                    p.y += y;
                    if effects {
                        p.glow(0.0, x, 2.0, 13.0, solid(c).opacity(0.95));
                    }
                    p.band(0.0, x, 2.2 * k, whiter(solid(c), 0.55));
                    p.y -= y;
                }
            }
            Scene::Swell => {
                let y = move |shift: f32| move |at: f32| ((x - at) * 0.05 / k + t * 1.3 + shift).sin() * 3.4 * k * smooth(0.0, 40.0, at + 8.0);
                let n = steps(x, 6.0);
                for (shift, wide, c) in [(1.3, h + 5.0 * k, solid(from).opacity(0.35)), (0.6, h + 2.0 * k, solid(from).opacity(0.6)), (0.0, h, solid(to))] {
                    let y = y(shift);
                    p.line((0..=n).map(|i| x * i as f32 / n as f32).map(|at| (at, y(at))), wide, c);
                    if start && shift == 0.0 {
                        p.dot(0.0, y(0.0), wide / 2.0, c);
                    }
                }
            }
            Scene::Log => {
                // three blows and a rest
                let turn = (t % 2.4) / 0.4;
                let blow = if turn < 3.0 { 1.0 - turn.fract() } else { 0.0 };
                let tall = h + 5.0 * k;
                p.y += blow.powi(4) * 1.5 * k;
                p.rect(0.0, -tall / 2.0, x, tall, 2.0, down(solid(from), solid(to)));
                for i in 0..steps(x, 34.0 * k) {
                    let own = hash(i as i32 + 11);
                    let (at, y) = ((i as f32 + own * 0.5) * 34.0 * k, (own - 0.5) * tall * 0.6);
                    let long = ((14.0 + own * 22.0) * k).min(x - at - 4.0);
                    p.rect(at, y, long, 1.0, 0.0, solid(0x4A230B).opacity(0.7));
                    if own > 0.6 && at + 8.0 * k < x {
                        p.ring(at + 5.0 * k, -y * 0.7, 3.2 * k, 2.0 * k, 1.0, solid(0x4A230B).opacity(0.8));
                    }
                }
                if effects && blow > 0.0 {
                    let r = (6.0 + 30.0 * (1.0 - blow)) * k;
                    p.ring(x, 0.0, r, r, 2.5 * k * blow, solid(0xFFE0A8).opacity(blow));
                    p.rect((x - 60.0 * k).max(0.0), -tall / 2.0, x.min(60.0 * k), tall, 2.0, across(white(0.0), white(blow * 0.6)));
                }
            }
            Scene::Eyes => {
                let gap = 21.0 * k;
                let n = steps(x, gap);
                let gap = x / n as f32;
                for i in 0..n {
                    let at = x - (i as f32 + 0.5) * gap - 6.0 * k;
                    if at < 7.0 * k { continue }
                    // away, back at you, away: one after another down the row
                    let look = ((t * 1.5 - i as f32 * 0.22).sin() * 3.0).clamp(-1.0, 1.0);
                    let blink = (t * 0.45 + hash(i as i32) * 5.0).fract() < 0.05;
                    let r = 4.1 * k;
                    for side in [-1.0, 1.0] {
                        let ex = at + side * r * 0.98;
                        if blink {
                            p.rect(ex - r, -0.8 * k, r * 2.0, 1.6 * k, 0.8, white(0.95));
                        } else {
                            p.dot(ex, 0.0, r + 0.8, black(0.55));
                            p.dot(ex, 0.0, r, white(1.0));
                            p.dot(ex + look * r * 0.45, 0.4 * k, r * 0.48, solid(0x20150F));
                        }
                    }
                }
            }
            Scene::Road => {
                let tall = h + 7.0 * k;
                p.rect(0.0, -tall / 2.0 - 1.5 * k, x, tall + 3.0 * k, 0.0, across(solid(from), solid(to)));
                p.rect(0.0, -tall / 2.0, x, tall, 0.0, down(solid(0x4A4F58), solid(0x30343B)));
                let gap = 20.0 * k;
                for i in 0..steps(x, gap) + 1 {
                    let at = x - i as f32 * gap - (t * 45.0 * k) % gap;
                    let left = at.max(0.0);
                    p.rect(left, -0.9 * k, (at + 11.0 * k).min(x) - left, 1.8 * k, 0.5, solid(0xFFE27A));
                }
            }
            Scene::Hill => {
                // the blur of his run, above the ground
                if effects {
                    for (i, c) in [from, 0xFFFFFF, to, from, to].into_iter().enumerate() {
                        let long = (110.0 + 90.0 * hash(i as i32) + 30.0 * (t * 9.0 + i as f32 * 2.0).sin()) * k;
                        let y = -h / 2.0 - (4.0 + i as f32 * 4.2) * k;
                        p.rect((x - long).max(0.0), y, long.min(x), 2.4 * k, 1.0, across(solid(c).opacity(0.0), solid(c).opacity(0.85)));
                    }
                }
                let soil = (h + 9.0 * k).min(h + 12.0);
                let tile = soil / 2.6;
                let n = steps(x, tile);
                p.rect(0.0, -h / 2.0, x, soil, 0.0, solid(0x8A4110));
                for i in 0..n {
                    let at = i as f32 * tile;
                    for row in 0..3 {
                        if (i + row) % 2 == 0 {
                            let y = -h / 2.0 + row as f32 * tile;
                            p.rect(at, y, tile.min(x - at), tile.min(soil - row as f32 * tile), 0.0, solid(0xE08A35));
                        }
                    }
                }
                p.rect(0.0, -h / 2.0 - 1.0, x, h * 0.35 + 2.0 * k, 0.0, down(solid(0x9CF25B), solid(GRASS)));
                for i in 0..n {
                    let at = (i as f32 + 0.5) * tile;
                    if at + tile * 0.4 < x {
                        p.rect(at - tile * 0.3, -h * 0.15 + 0.5 * k, tile * 0.6, 3.4 * k, tile * 0.3, solid(GRASS));
                    }
                }
            }
            Scene::Tasks => {
                let tall = h + 6.0 * k;
                let edge = 1.6 * k;
                p.rect(0.0, -tall / 2.0 - edge, w, tall + edge * 2.0, 2.0, solid(0x10151C));
                p.rect(edge, -tall / 2.0, w - edge * 2.0, tall, 1.0, solid(0x24473A));
                let n = steps(w, 16.0 * k);
                let gap = w / n as f32;
                for i in 0..n {
                    let at = i as f32 * gap;
                    if at >= x { break }
                    // the last one is being done
                    let blink = if at + gap > x { 0.55 + 0.45 * (t * 7.0).sin() } else { 1.0 };
                    let wide = (gap - edge).min(x - at);
                    p.rect(at + edge, -tall / 2.0 + 0.5, wide - edge * 0.5, tall - 1.0, 1.0, down(solid(0x8CFF9A), solid(0x2FC94F)).opacity(blink));
                    p.rect(at + edge, -tall / 2.0 + 0.5, wide - edge * 0.5, tall * 0.25, 1.0, white(0.4 * blink));
                }
            }
            Scene::Strings => {
                // a very small violin
                let n = steps(x, 4.0);
                p.rect(0.0, -6.5 * k, x, 13.0 * k, 0.0, down(solid(0x6B3416).opacity(0.85), solid(0x35180A).opacity(0.85)));
                for i in 0..4 {
                    let y = (i as f32 - 1.5) * 3.2 * k;
                    let played = ((t * 1.1) as i32 + i) % 4 == 0;
                    let c = mix(from, 0xFFFFFF, 0.35);
                    if played && effects {
                        let ring = (t * 1.1).fract();
                        let high = 2.2 * k * (1.0 - ring) * (t * 47.0).sin();
                        p.line((0..=n).map(|j| x * j as f32 / n as f32).map(|at| (at, y + high * (at / x.max(1.0) * PI * 3.0).sin())), 1.6 * k, whiter(c, 0.6));
                    } else {
                        p.rect(0.0, y - 0.6 * k, x, 1.1 * k, 0.0, c.opacity(0.85));
                    }
                }
                // the bow goes to and fro
                let bow = x - (34.0 + 16.0 * (t * 2.3).sin()) * k;
                if bow > 6.0 {
                    p.line([(bow - 5.0 * k, 11.0 * k), (bow + 5.0 * k, -13.0 * k)], 2.4 * k, solid(0xE9D3B0));
                }
            }
        }
    }).into_any_element()];
    let note = match scene {
        Scene::Stripes => Some(format!("LOADING{:<3} {:.0}%", ["", ".", "..", "..."][(t * 2.5) as usize % 4], bar.frac * 100.0)),
        Scene::Tasks if x > 170.0 * k => Some("TOTAL TASKS COMPLETED".into()),
        _ => None,
    };
    if let Some(note) = note.filter(|_| x > 110.0 * k) {
        let bottom = h / 2.0 + if scene == Scene::Tasks { 6.0 } else { 7.0 } * k + h / 2.0;
        all.push(div().absolute().left(px(3.)).bottom(px(bottom)).text_size(px(9.5 * k.min(1.4))).line_height(px(13. * k.min(1.4))).font_weight(FontWeight::BOLD).whitespace_nowrap().text_color(white(0.9)).child(note).into_any_element());
    }
    all
}

/// What lies ahead of a figure `wide` px wide, on the part that hasn't played.
pub(crate) fn ahead(bar: &Bar, what: Ahead, wide: f32) -> Vec<AnyElement> {
    let (x, w, h, k, t) = (bar.x(), bar.w, bar.h, bar.k, clock(bar));
    let from = x + wide * 0.4;
    // they lie still, and the figure gets to them
    let places = move |gap: f32| {
        let n = steps(w, gap);
        let gap = w / n as f32;
        (0..n).map(move |i| (i, (i as f32 + 0.5) * gap)).filter(move |(_, at)| *at > from)
    };
    let drawing = |paint: Box<dyn FnOnce(&mut Pen)>| vec![stage(move |p, _| paint(p)).into_any_element()];
    match what {
        Ahead::Nothing => Vec::new(),
        Ahead::Stars => drawing(Box::new(move |p| {
            // over the night Nyan Cat flies through, before and behind it
            for i in 0..steps(w, 34.0).min(60) as i32 {
                let life = t * 0.9 + hash(i) * 5.0;
                let at = (hash(i * 5 + 1) * w - t * 26.0 * (0.6 + 0.8 * hash(i + 60))).rem_euclid(w);
                let y = (hash(i * 3 + 2) - 0.85) * 34.0 * k;
                let (step, u) = ((life.fract() * 6.0) as i32, 1.6 * k);
                // a point that opens to a cross and goes out, in square pixels
                let mut block = |dx: i32, dy: i32| p.rect(at + dx as f32 * u, y + dy as f32 * u, u, u, 0.0, white(0.95));
                match step {
                    0 | 5 => block(0, 0),
                    1 | 4 => for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] { block(dx, dy) },
                    _ => for (dx, dy) in [(2, 0), (-2, 0), (0, 2), (0, -2), (1, 0), (-1, 0), (0, 1), (0, -1)] { block(dx * (step - 1), dy * (step - 1)) },
                }
            }
        })),
        Ahead::Pellets(color) => drawing(Box::new(move |p| {
            for (i, at) in places(17.0 * k) {
                // every sixth is a big one that blinks
                let big = i % 6 == 0;
                let r = if big { 4.2 + (t * 5.0).sin() * 0.7 } else { 2.0 } * k + h * 0.08;
                p.dot(at, 0.0, r, solid(color));
            }
        })),
        Ahead::Rings => drawing(Box::new(move |p| {
            for (_, at) in places(46.0 * k) {
                let turn = (t * 3.6).cos();
                let r = 5.4 * k;
                let rx = (turn.abs() * r).max(1.2 * k);
                p.ring(at, -h / 2.0 - 5.0 * k, rx, r, 2.0 * k, solid(if turn > 0.0 { 0xFFD21F } else { 0xE8A100 }));
                p.dot(at - rx * 0.6, -h / 2.0 - 8.0 * k, 0.9 * k, white(0.9));
            }
        })),
        Ahead::Coins => drawing(Box::new(move |p| {
            for (i, at) in places(42.0 * k) {
                let turn = (t * 3.0 + i as f32 * 0.5).cos();
                let (r, y) = (5.8 * k, -(t * 2.4 + i as f32 * 0.8).sin() * 1.2 * k);
                let rx = (turn.abs() * r).max(1.1 * k);
                p.oval(at, y, rx, r, solid(0xB9770E));
                p.oval(at, y, rx * 0.8, r * 0.8, solid(0xFFD45C));
                if rx > 3.0 * k {
                    // the letter of the dogecoin
                    p.rect(at - rx * 0.32, y - r * 0.45, rx * 0.2, r * 0.9, 0.0, solid(0x9A5F08));
                    p.ring(at + rx * 0.02, y, rx * 0.36, r * 0.45, 1.2 * k, solid(0x9A5F08));
                }
            }
        })),
        Ahead::Treats(food) => places(58.0 * k)
            .map(|(i, at)| {
                let (r, hop) = (13.0 * k, (t * 3.0 + i as f32 * 1.1).sin().abs() * 2.5 * k);
                div().absolute().left(px(at - r)).top(px(h / 2.0 - r * 0.72 - hop)).w(px(r * 2.0)).h(px(r * 1.44)).flex().items_center().justify_center().text_size(px(r)).line_height(px(r * 1.44)).child(food).into_any_element()
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn colours_run_from_the_first_to_the_last_and_round_without_a_step() {
        let c = [0xFF0000, 0x00FF00, 0x0000FF];
        assert_eq!(run(c, 0.0), solid(0xFF0000));
        assert_eq!(run(c, 0.5), solid(0x00FF00));
        assert_eq!(run(c, 1.0), solid(0x0000FF));
        for i in 0..60 {
            let (a, b) = (Rgba::from(ramp(c, i as f32 / 60.0)), Rgba::from(ramp(c, (i + 1) as f32 / 60.0)));
            assert!((a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 0.3, "{i}");
        }
    }

    #[::core::prelude::v1::test]
    fn a_wide_bar_never_takes_more_pieces_than_the_limit() {
        assert_eq!(steps(0.0, 5.0), 1);
        assert_eq!(steps(100.0, 5.0), 20);
        assert_eq!(steps(20000.0, 4.0), 260);
    }

    #[::core::prelude::v1::test]
    fn a_loop_starts_again_after_its_last_picture() {
        let (.., n, secs) = Kind::Flames.loop_of();
        assert_eq!(loop_frame(Kind::Flames, 0.0), 0);
        assert_eq!(loop_frame(Kind::Flames, secs * (n as f64 - 0.5) / n as f64), n - 1);
        assert_eq!(loop_frame(Kind::Flames, secs), 0);
    }
}
