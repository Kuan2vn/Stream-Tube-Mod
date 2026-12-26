//! Stream Tube patch: a part of the window drawn larger, like a page zoomed with two
//! fingers in a browser. Everything in it is laid out as always; it is painted larger
//! and moved, text at its real size on screen, and the pointer is brought back to
//! where things were laid out before hit tests and listeners see it.
use super::*;
use crate::{
    AtlasKey, BackGestureEvent, LongPressEvent, MouseDownEvent, MouseExitEvent, MousePressureEvent, Pixels, PinchEvent, Primitive, ScaledPixels, ScrollDelta,
    ScrollEvent, TouchDragEvent,
};

/// How a part of the window is magnified: a point `p` in it shows at `p * by + shift`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnify {
    /// How much larger.
    pub by: f32,
    /// Where the window's corner would be.
    pub shift: Point<Pixels>,
    /// The size letters and icons are made for. While it differs from `by`, the ones
    /// there are get stretched, so that a movement doesn't make new ones every frame.
    pub text: f32,
    /// Nothing shows outside of this part of the window.
    pub clip: Option<Bounds<Pixels>>,
}

impl Magnify {
    /// Where on the window a point in the magnified part is.
    pub fn to_screen(&self, p: Point<Pixels>) -> Point<Pixels> {
        point(p.x * self.by + self.shift.x, p.y * self.by + self.shift.y)
    }

    /// The point in the magnified part that shows at `p`.
    pub fn from_screen(&self, p: Point<Pixels>) -> Point<Pixels> {
        point((p.x - self.shift.x) / self.by, (p.y - self.shift.y) / self.by)
    }

    fn bounds_to_screen(&self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds::from_corners(self.to_screen(b.origin), self.to_screen(b.bottom_right()))
    }

    /// The same for a rectangle.
    pub fn bounds_from_screen(&self, b: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds::from_corners(self.from_screen(b.origin), self.from_screen(b.bottom_right()))
    }

    /// A mouse event as the magnified part should see it.
    pub(super) fn event(&self, event: &dyn Any) -> Option<Box<dyn Any>> {
        fn at<E: Clone + 'static>(event: &dyn Any, change: impl FnOnce(&mut E)) -> Option<Box<dyn Any>> {
            let mut event = event.downcast_ref::<E>()?.clone();
            change(&mut event);
            Some(Box::new(event))
        }
        at(event, |e: &mut MouseMoveEvent| e.position = self.from_screen(e.position))
            .or_else(|| at(event, |e: &mut MouseDownEvent| e.position = self.from_screen(e.position)))
            .or_else(|| at(event, |e: &mut MouseUpEvent| e.position = self.from_screen(e.position)))
            .or_else(|| at(event, |e: &mut MouseExitEvent| e.position = self.from_screen(e.position)))
            .or_else(|| at(event, |e: &mut MousePressureEvent| e.position = self.from_screen(e.position)))
            .or_else(|| at(event, |e: &mut PinchEvent| e.position = self.from_screen(e.position)))
            .or_else(|| {
                at(event, |e: &mut ScrollEvent| {
                    e.position = self.from_screen(e.position);
                    // what is under the fingers moves as far as they do
                    if !e.modifiers.control {
                        e.delta = match e.delta {
                            ScrollDelta::Pixels(d) => ScrollDelta::Pixels(d.map(|v| v / self.by)),
                            ScrollDelta::Lines(d) => ScrollDelta::Lines(d.map(|v| v / self.by)),
                        };
                    }
                })
            })
            .or_else(|| {
                at(event, |e: &mut LongPressEvent| {
                    e.start_position = self.from_screen(e.start_position);
                    e.position = self.from_screen(e.position);
                })
            })
            .or_else(|| at(event, |e: &mut TouchDragEvent| self.touch_drag(e)))
            .or_else(|| at(event, |e: &mut BackGestureEvent| e.start_position = self.from_screen(e.start_position)))
    }

    fn touch_drag(&self, e: &mut TouchDragEvent) {
        e.start_position = self.from_screen(e.start_position);
        e.position = self.from_screen(e.position);
    }
}

impl Window {
    /// How the part being drawn, or whose listener is running, is magnified.
    pub fn magnify(&self) -> Option<Magnify> {
        self.magnify
    }

    /// Where on the window a point is that the current listener or element knows,
    /// for something shown outside of the magnified part.
    pub fn on_screen(&self, p: Point<Pixels>) -> Point<Pixels> {
        self.magnify.map_or(p, |m| m.to_screen(p))
    }

    /// Draws what `f` does magnified; to be called around every phase of an element.
    pub fn with_magnify<R>(&mut self, magnify: Option<Magnify>, f: impl FnOnce(&mut Self) -> R) -> R {
        let Some(m) = magnify else { return f(self) };
        self.invalidator.debug_assert_paint_or_prepaint();
        let around = match self.content_mask_stack.last() {
            Some(mask) => self.magnify.map_or(mask.bounds, |m| m.bounds_to_screen(mask.bounds)),
            None => Bounds { origin: Point::default(), size: self.viewport_size },
        };
        let around = m.clip.map_or(around, |clip| around.intersect(&clip));
        let before = self.magnify.replace(m);
        self.content_mask_stack.push(ContentMask { bounds: m.bounds_from_screen(around) });
        let result = f(self);
        self.content_mask_stack.pop();
        self.magnify = before;
        result
    }

    /// The same for one thing of its usual size, a menu for example, whose corner is laid
    /// out at `at`, and which shows at `shown` on the window.
    pub(crate) fn unmagnified(&self, at: Point<Pixels>, shown: Point<Pixels>) -> Option<Magnify> {
        self.magnify.map(|_| {
            let s = self.scale_factor;
            Magnify { by: 1., shift: (shown - at).map(|v| px((v.0 * s).round() / s)), text: 1., clip: None }
        })
    }

    /// What shows of the window where no other mask is set.
    pub(super) fn outer_mask(&self) -> Bounds<Pixels> {
        let window = Bounds { origin: Point::default(), size: self.viewport_size };
        self.magnify.map_or(window, |m| m.bounds_from_screen(m.clip.map_or(window, |clip| clip.intersect(&window))))
    }

    /// Letters and icons made for a magnification that is over are dropped when all is
    /// drawn anew. To be called outside of drawing, before the change.
    pub fn forget_magnified_text(&mut self) {
        self.magnified_stale.extend(self.magnified_tiles.drain());
        self.refresh();
    }

    pub(super) fn drop_stale_text(&mut self) {
        // a view drawn from its cache would still show them
        if self.refreshing {
            for key in std::mem::take(&mut self.magnified_stale) {
                self.sprite_atlas.remove(&key);
            }
        }
    }

    /// The scale letters and icons are made at, and how much that has to be stretched.
    pub(super) fn text_scale(&self) -> (f32, f32) {
        match self.magnify {
            Some(m) => (self.scale_factor * m.text, m.by / m.text),
            None => (self.scale_factor, 1.),
        }
    }

    pub(super) fn note_magnified(&mut self, key: impl Into<AtlasKey>) {
        if self.magnify.is_some_and(|m| m.text != 1.) {
            let key = key.into();
            if !self.magnified_tiles.contains(&key) {
                self.magnified_tiles.insert(key);
            }
        }
    }

    /// Everything painted goes through here into the scene.
    pub(super) fn insert_primitive(&mut self, primitive: impl Into<Primitive>) {
        let mut primitive = primitive.into();
        if let Some(m) = self.magnify {
            primitive.shift(self.device_shift(&m));
            if let Some(clip) = m.clip {
                primitive.clip(clip.map(|v| ScaledPixels((v.0 * self.scale_factor).round())));
            }
        }
        self.next_frame.scene.insert_primitive(primitive);
    }

    pub(super) fn shifted(&self, mut bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
        if let Some(m) = self.magnify {
            bounds.origin += self.device_shift(&m);
        }
        bounds
    }

    fn device_shift(&self, m: &Magnify) -> Point<ScaledPixels> {
        m.shift.map(|v| ScaledPixels((v.0 * self.scale_factor).round()))
    }
}
