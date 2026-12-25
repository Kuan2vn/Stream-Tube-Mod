//! What the seek bar does under the pointer, after the Cone player: a click or a seek
//! sends a light both ways from that place, a soft spot follows the pointer, the bar's
//! own light draws back while it is dragged and swells when it is let go, and a new video
//! begins with one sweep. Frames are asked for only while one of these moves.
use super::bar_light::{self, Key, Kind, Touches, smooth};
use gpui_kit::*;
use std::time::{Duration, Instant};

const RING: Duration = Duration::from_millis(900);
const SWEEP: Duration = Duration::from_millis(1400);

pub(crate) struct Touch {
    /// where on the bar (0 to 1), and since when
    rings: Vec<(f32, Instant)>,
    sweep: Option<Instant>,
    video: String,
    /// the last keyboard seek that was seen
    pub serial: u64,
    /// how far the spot under the pointer is lit, and where it is in px
    grip: f32,
    grip_x: f32,
    /// how far the bar's own light is out, 0 while dragged
    bloom: f32,
    at: Instant,
}

/// A soft light at `x` px, reaching `left` and `right` px from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    x: f32,
    left: f32,
    right: f32,
    strength: f32,
}

impl Touch {
    pub(crate) fn new() -> Self {
        Touch { rings: Vec::new(), sweep: None, video: String::new(), serial: 0, grip: 0.0, grip_x: 0.0, bloom: 1.0, at: Instant::now() }
    }

    /// A seek to `frac` of the bar.
    pub(crate) fn ring(&mut self, frac: f32, now: Instant) {
        // a held arrow key is one long seek, not a flicker
        if self.rings.last().is_some_and(|r| now.duration_since(r.1) < Duration::from_millis(140)) {
            return;
        }
        self.rings.push((frac.clamp(0.0, 1.0), now));
        if self.rings.len() > 3 {
            self.rings.remove(0);
        }
    }

    /// `video` is on the bar now; `fresh` when it has just started.
    pub(crate) fn shows(&mut self, video: &str, fresh: bool, now: Instant) {
        if self.video != video {
            if fresh || !self.video.is_empty() {
                self.sweep = Some(now);
            }
            self.video = video.into();
            self.rings.clear();
        }
    }

    /// Moves everything on to `now`; true while it has to go on. `pointer` is where on
    /// the bar the pointer is, in px.
    pub(crate) fn step(&mut self, pointer: Option<f32>, held: bool, now: Instant) -> bool {
        let passed = now.duration_since(self.at).as_secs_f32().min(0.05);
        self.at = now;
        let mut moving = false;
        let mut toward = |v: &mut f32, to: f32, seconds: f32, near: f32| {
            *v += (to - *v) * (1.0 - (-passed / seconds).exp());
            if (to - *v).abs() < near {
                *v = to;
            } else {
                moving = true;
            }
        };
        if let Some(x) = pointer {
            if self.grip < 0.02 {
                self.grip_x = x;
            }
            toward(&mut self.grip_x, x, 0.045, 0.4);
        }
        toward(&mut self.grip, if pointer.is_some() { 1.0 } else { 0.0 }, 0.09, 0.02);
        toward(&mut self.bloom, if held { 0.0 } else { 1.0 }, if held { 0.06 } else { 0.21 }, 0.02);
        self.rings.retain(|r| now.duration_since(r.1) < RING);
        self.sweep = self.sweep.filter(|t| now.duration_since(*t) < SWEEP);
        moving || !self.rings.is_empty() || self.sweep.is_some()
    }

    /// Ends whatever runs, for a bar without these effects.
    pub(crate) fn rest(&mut self) {
        self.rings.clear();
        self.sweep = None;
        (self.grip, self.bloom) = (0.0, 1.0);
    }

    /// How far the bar's own light is out, 0 to 1.
    pub(crate) fn bloom(&self) -> f32 {
        self.bloom
    }

    /// What runs now, on a bar `w` px wide of which everything is `zoom` times as large.
    pub(crate) fn touches(&self, w: f32, zoom: f32, now: Instant) -> Touches {
        let w = w / zoom;
        let part = |since: Instant, of: Duration| (now.duration_since(since).as_secs_f32() / of.as_secs_f32()).min(1.0);
        let mut all = Touches::default();
        for (to, (frac, since)) in all.rings.iter_mut().zip(&self.rings) {
            *to = (frac * w, part(*since, RING));
        }
        if let Some(since) = self.sweep {
            let at = smooth(0.0, 1.0, part(since, SWEEP));
            all.sweep = (at * w, (std::f32::consts::PI * at).sin() * 0.75);
        }
        all.grip = ((self.grip_x / zoom).clamp(0.0, w), 0.3 * self.grip);
        all
    }

    /// The same as spots of their own, for a bar whose light doesn't take them in.
    pub(crate) fn spots(&self, w: f32, zoom: f32, now: Instant) -> Vec<Spot> {
        let touches = self.touches(w, zoom, now);
        let mut all: Vec<Spot> = touches
            .spots(w / zoom)
            .chain([(touches.grip.0, 42.0, 42.0, touches.grip.1)])
            .map(|(x, left, right, strength)| Spot { x: x * zoom, left: left * zoom, right: right * zoom, strength })
            .collect();
        all.retain(|s| s.strength > 0.01);
        all
    }
}

/// `spots` as light on a bar `w` by `h` px whose played part ends in `color`.
pub(crate) fn draw(spots: Vec<Spot>, w: f32, h: f32, zoom: f32, color: Hsla) -> Vec<AnyElement> {
    let c = Rgba::from(color);
    let color = [c.r, c.g, c.b].into_iter().fold(0u32, |all, v| all << 8 | (v.clamp(0.0, 1.0) * 255.0).round() as u32);
    spots
        .into_iter()
        .map(|s| {
            // the picture goes on a little beyond where a spot is said to end
            let (left, right) = (s.left * bar_light::GLOW_OVER, s.right * bar_light::GLOW_OVER);
            let tall = (h / 2.0 + 8.0 * zoom) * bar_light::GLOW_OVER;
            div()
                .absolute()
                .left(px(s.x - left))
                .top(px(h / 2.0 - tall))
                .w(px(left + right))
                .h(px(tall * 2.0))
                .opacity(s.strength.min(1.0))
                .child(
                    canvas(|_, _, _| {}, move |b, _, window, cx| {
                        let Some(picture) = bar_light::light(Key { kind: Kind::Glow, colors: [color; 3] }) else { return };
                        let middle = b.left() + px(left);
                        let bar = Bounds::new(point(b.left() - px(s.x - left), b.center().y - px(h / 2.0)), size(px(w), px(h)));
                        // each side is as long as it should be
                        for (from, to, reach) in [(b.left(), middle, left), (middle, b.right(), right)] {
                            let whole = Bounds::new(point(middle - px(reach), b.top()), size(px(reach * 2.0), b.size.height));
                            let side = Bounds::new(point(from, b.top()), size(to - from, b.size.height));
                            // and once more on the bar itself, which turns white there
                            for seen in [side, side.intersect(&bar)] {
                                let _ = if bar_light::ADDS {
                                    window.paint_light(seen, whole, picture.clone())
                                } else {
                                    window.paint_image(seen, whole, Corners::default(), picture.clone(), 0, false)
                                };
                            }
                        }
                        for old in bar_light::forget_old() {
                            cx.drop_image(old, Some(window));
                        }
                    })
                    .size_full(),
                )
                .into_any_element()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_seek_sends_a_light_both_ways_and_then_it_rests() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut t = Touch::new();
        t.at = start;
        t.ring(0.5, at(0));
        t.ring(0.6, at(60));
        assert!(t.step(None, false, at(100)));
        let spots = t.spots(1000.0, 1.0, at(100));
        assert_eq!(spots.len(), 2, "one ring for two seeks at once: {spots:?}");
        assert!(spots[0].x > 540.0 && spots[1].x < 460.0 && spots[0].strength > 0.8, "{spots:?}");
        // they stay on the bar
        t.ring(0.99, at(300));
        assert!(t.spots(1000.0, 1.0, at(800)).iter().all(|s| (0.0..=1000.0).contains(&s.x)));
        assert!(!t.step(None, false, at(1300)));
        assert!(t.spots(1000.0, 1.0, at(1300)).is_empty());
    }

    #[::core::prelude::v1::test]
    fn the_spot_follows_the_pointer_and_dragging_draws_the_light_back() {
        let start = Instant::now();
        let mut t = Touch::new();
        let run = |t: &mut Touch, pointer, held, from: u64| (0..60).filter(|i| t.step(pointer, held, start + Duration::from_millis(from + i * 16))).count();
        let frames = run(&mut t, Some(300.0), true, 0);
        assert!(frames > 5 && frames < 50, "{frames}");
        assert_eq!((t.grip, t.grip_x, t.bloom), (1.0, 300.0, 0.0));
        // in the px of a small bar
        assert_eq!(t.touches(500.0, 0.5, start).grip, (600.0, 0.3));
        run(&mut t, None, false, 2000);
        assert_eq!((t.grip, t.bloom()), (0.0, 1.0));
    }

    #[::core::prelude::v1::test]
    fn only_a_new_video_is_swept() {
        let now = Instant::now();
        let mut t = Touch::new();
        t.shows("a", false, now);
        assert!(t.sweep.is_none(), "a player opened in the middle of a video");
        t.shows("b", false, now);
        assert!(t.sweep.is_some());
        t.sweep = None;
        t.shows("b", true, now);
        assert!(t.sweep.is_none());
        assert_eq!(Touch::new().spots(500.0, 1.0, now), []);
    }
}
