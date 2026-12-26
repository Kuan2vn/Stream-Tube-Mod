//! A closer look at the page, as two fingers give in a browser: a pinch on the touchpad,
//! or Ctrl and the wheel, over the title, the comments or a list enlarges the page where
//! the pointer is, video included; the bars around it stay. What is under the pointer
//! stays there, two fingers or the wheel move the page about, and once its edge is
//! reached they scroll as always. Over the video the picture itself is zoomed instead
//! (see `player::view`). The enlarging is done where things are painted (`Magnify` in
//! the vendored GPUI), so nothing is laid out anew and text is sharp.
use super::*;
use crate::player::aspect::Zoom;
use crate::player::view::PlayerView;
use std::cell::Cell;
use std::time::{Duration, Instant};

const MOST: f32 = 5.;
/// So long after the last change text is made anew in its new size.
const SETTLE: Duration = Duration::from_millis(160);
/// How long the note with the zoom stays.
const NOTE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy)]
struct State {
    now: Zoom,
    to: Zoom,
    /// the size text is made for
    text: f32,
    /// the pointer at the last change, from the page's corner
    at: (f32, f32),
    changed: Option<Instant>,
    drawn: Instant,
    easing: bool,
    watched: bool,
}

thread_local!(static STATE: Cell<State> = Cell::new(State {
    now: Zoom::default(),
    to: Zoom::default(),
    text: 1.,
    at: (0., 0.),
    changed: None,
    drawn: Instant::now(),
    easing: false,
    watched: false,
}));

fn change(f: impl FnOnce(&mut State)) -> State {
    let mut s = STATE.get();
    f(&mut s);
    STATE.set(s);
    s
}

/// Whether the page is, or is getting, larger than usual.
pub fn on() -> bool {
    STATE.get().to.on()
}

/// How close the page is right now.
pub fn now() -> f32 {
    STATE.get().now.by
}

fn page(cx: &App) -> Option<Bounds<Pixels>> {
    cx.try_global::<crate::ui::slot::PageClip>()?.0.get()
}

fn sizes(page: Bounds<Pixels>) -> (f32, f32) {
    (page.size.width.into(), page.size.height.into())
}

/// How what is on the page is painted now, None in its usual size.
pub fn magnify(window: &Window, cx: &App) -> Option<Magnify> {
    let s = STATE.get();
    let page = page(cx).filter(|_| s.now.on())?;
    let area = sizes(page);
    let zoom = s.now.kept(area, area);
    let middle = page.center();
    let device = window.scale_factor();
    let shift = |middle: Pixels, moved: f32| px(((f32::from(middle) * (1. - zoom.by) + moved) * device).round() / device);
    Some(Magnify {
        by: zoom.by,
        shift: point(shift(middle.x, zoom.x * area.0), shift(middle.y, zoom.y * area.1)),
        text: s.text,
        clip: Some(page),
    })
}

/// Another page, or the video in fullscreen: in its usual size, at once. While drawing.
pub fn reset(window: &mut Window) {
    if STATE.get().to.on() || STATE.get().now.on() {
        change(|s| (s.now, s.to, s.text, s.changed) = (Zoom::default(), Zoom::default(), 1., None));
        window.forget_magnified_text();
    }
}

/// The whole page again.
pub fn show_all(window: &mut Window, cx: &mut App) {
    change(|s| s.to = Zoom::default());
    moved(false, window, cx);
}

/// `times` as close to what is at `at` on the window. `at_once` for fingers, which are
/// smooth by themselves.
pub fn closer(times: f32, at: Point<Pixels>, at_once: bool, window: &mut Window, cx: &mut App) {
    let Some(page) = page(cx).filter(|_| !cx.global::<crate::ui::app::UiState>().fullscreen) else { return };
    let (area, at) = (sizes(page), at - page.origin);
    change(|s| {
        s.at = (at.x.into(), at.y.into());
        s.to = s.to.closer(times.min(MOST / s.to.by), s.at, area, area);
    });
    moved(at_once, window, cx);
}

/// Moves the enlarged page; false when it is at its edge already.
fn pan(by: Point<Pixels>, at_once: bool, window: &mut Window, cx: &mut App) -> bool {
    let Some(page) = page(cx) else { return false };
    let (area, before) = (sizes(page), STATE.get().to);
    let to = before.moved((by.x.into(), by.y.into()), area, area);
    let far = |a: f32, b: f32, of: f32| (a - b).abs() * of > 0.5;
    // a scroll down that has nowhere to go here is the page's, also when it is a bit slanted
    let went = if by.y.abs() >= by.x.abs() { far(to.y, before.y, area.1) } else { far(to.x, before.x, area.0) };
    if went {
        change(|s| s.to = to);
        moved(at_once, window, cx);
    }
    went
}

fn moved(at_once: bool, window: &mut Window, cx: &mut App) {
    let still = cx.reduce_motion() || !crate::store::settings_snapshot().animations;
    let s = change(|s| {
        s.changed = Some(Instant::now());
        if at_once || still {
            s.now = s.to;
        }
    });
    window.refresh();
    if s.now != s.to && !s.easing {
        change(|s| (s.easing, s.drawn) = (true, Instant::now()));
        window.on_next_frame(ease);
    }
    if !s.watched {
        change(|s| s.watched = true);
        window
            .spawn(cx, async move |cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(60)).await;
                    if cx.update(|window, cx| settled(window, cx)).unwrap_or(true) {
                        break;
                    }
                }
                change(|s| s.watched = false);
            })
            .detach();
    }
}

fn ease(window: &mut Window, _: &mut App) {
    let s = change(|s| {
        let passed = std::mem::replace(&mut s.drawn, Instant::now()).elapsed().as_secs_f32().min(0.05);
        s.now = s.now.toward(s.to, 1. - (-passed / 0.05).exp());
        s.easing = s.now != s.to;
    });
    window.refresh();
    if s.easing {
        window.on_next_frame(ease);
    }
}

/// After the last change: an even size, text made for it, and the note gone.
/// True when all of it is done.
fn settled(window: &mut Window, cx: &mut App) -> bool {
    let s = STATE.get();
    let Some(since) = s.changed.map(|at| at.elapsed()) else { return true };
    if since < SETTLE || s.now != s.to {
        return false;
    }
    let even = ((s.to.by * 20.).round() / 20.).max(1.);
    if let Some(page) = page(cx).filter(|_| (even - s.to.by).abs() > 0.0005) {
        let area = sizes(page);
        change(|s| {
            s.to = s.to.closer(even / s.to.by, s.at, area, area);
            // (a rounding error away otherwise)
            if s.to.on() {
                s.to.by = even;
            }
        });
        if !s.easing {
            change(|s| (s.easing, s.drawn) = (true, Instant::now()));
            window.on_next_frame(ease);
        }
        window.refresh();
        return false;
    }
    if s.text != s.now.by {
        change(|s| s.text = s.now.by);
        window.forget_magnified_text();
    }
    if since > NOTE || !s.to.on() {
        change(|s| s.changed = None);
        window.refresh();
        return true;
    }
    false
}

/// What a turn of the wheel with Ctrl held, or its likes from a touchpad, does to the
/// size, and whether it is smooth by itself.
pub fn wheel_step(delta: ScrollDelta) -> (f32, bool) {
    match delta {
        ScrollDelta::Lines(d) => ((d.y.clamp(-6., 6.) * 0.075).exp(), false),
        ScrollDelta::Pixels(d) => ((f32::from(d.y) * 0.005).exp(), true),
    }
}

pub fn pinch_step(ev: &PinchEvent) -> f32 {
    1. + ev.delta.max(-0.9)
}

/// Over the page, in front of all on it: takes the gestures before what is below them.
/// `video` is the player when it shows its picture on the page.
pub fn gestures(video: Option<Entity<PlayerView>>) -> impl IntoElement {
    // whether the pointer is on the video, and that one takes `times`
    let on_video = move |at: Point<Pixels>, window: &Window, cx: &App| {
        let at = magnify(window, cx).map_or(at, |m| m.from_screen(at));
        let there = cx.global::<crate::ui::slot::PlayerSlot>().0.get().is_some_and(|b| b.contains(&at));
        video.clone().filter(|_| there)
    };
    let on_video_too = on_video.clone();
    // with the whole picture in view, the way back is the page's
    let takes = |video: &Entity<PlayerView>, times: f32, cx: &App| {
        video.read(cx).zoom_offered(cx).is_some_and(|zoomed| zoomed || times > 1. || !on())
    };
    deferred(
        canvas(
            |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let over = hitbox.clone();
                window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
                    if !phase.capture() || !over.should_handle_scroll(window) {
                        return;
                    }
                    let video = on_video(ev.position, window, cx);
                    if ev.modifiers.control {
                        let (times, at_once) = wheel_step(ev.delta);
                        if !video.is_some_and(|v| takes(&v, times, cx)) {
                            closer(times, ev.position, at_once, window, cx);
                            cx.stop_propagation();
                        }
                        return;
                    }
                    let fingers = matches!(ev.delta, ScrollDelta::Pixels(_));
                    // the wheel over the video may be its volume, and fingers move its picture
                    let videos = video.is_some_and(|v| {
                        (fingers && v.read(cx).zoom_offered(cx) == Some(true)) || (!fingers && crate::store::settings_snapshot().video_wheel_volume)
                    });
                    if on() && !videos && pan(ev.delta.pixel_delta(px(24.)), fingers, window, cx) {
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |ev: &PinchEvent, phase, window, cx| {
                    if !phase.capture() || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let times = pinch_step(ev);
                    if !on_video_too(ev.position, window, cx).is_some_and(|v| takes(&v, times, cx)) {
                        closer(times, ev.position, true, window, cx);
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// How close the page is, for a moment after a change; a click shows all of it again.
pub fn note() -> Option<impl IntoElement> {
    let s = STATE.get();
    let shown = s.to.on() && s.changed.is_some_and(|at| at.elapsed() < NOTE);
    shown.then(|| {
        deferred(
            div().absolute().left_0().right_0().top(px(12.)).flex().justify_center().child(
                div()
                    .id("page-zoom-note")
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(hsla(0., 0., 0., 0.75))
                    .text_sm()
                    .text_color(white())
                    .cursor_pointer()
                    .hover(|d| d.bg(hsla(0., 0., 0., 0.9)))
                    .child(icon("zoom-in").size_4().text_color(white()))
                    .child(format!("{}%", (s.to.by * 100.).round()))
                    .child(icon("x").size_3p5().text_color(white()))
                    .on_click(|_, window, cx| show_all(window, cx)),
            ),
        )
        .with_priority(1)
    })
}

/// Draws `child` the way the page is enlarged.
pub fn magnified(child: impl IntoElement) -> Magnified {
    Magnified { child: child.into_any_element() }
}

pub struct Magnified {
    child: AnyElement,
}

impl IntoElement for Magnified {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Magnified {
    type RequestLayoutState = ();
    type PrepaintState = Option<Magnify>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let m = magnify(window, cx);
        (window.with_magnify(m, |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Magnify> {
        let m = magnify(window, cx);
        window.with_magnify(m, |window| {
            self.child.prepaint(window, cx);
        });
        m
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        m: &mut Option<Magnify>,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_magnify(*m, |window| self.child.paint(window, cx));
    }
}
