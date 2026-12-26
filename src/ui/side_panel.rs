//! How the live chat and the playlist are shown: how wide they are beside the video,
//! how large what is in them is, and floating over the video. All of it is chosen in
//! the "⋮" menu of the panel, or by dragging its edges.
use super::app::{MenuContent, MenuWindow, OpenMenu};
use super::*;
use crate::i18n::t;
use crate::store::{self, Settings};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Chat,
    Queue,
}

/// The width without a choice of the user's: that of "Up next".
pub const NORMAL: f32 = 402.;
pub const SMALL: f32 = 300.;
pub const LARGE: f32 = 540.;
const NARROWEST: f32 = 260.;
const WIDEST: f32 = 900.;

/// Text and pictures in a panel, in percent.
const SCALES: std::ops::RangeInclusive<u32> = 60..=200;

/// The chosen width of a panel beside the video, None for the normal one.
pub fn chosen_width(s: &Settings) -> Option<f32> {
    (s.panel_width > 0).then(|| s.panel_width as f32)
}

/// A width that leaves the video at least half of the page.
pub fn fitting_width(w: f32, page: f32) -> f32 {
    w.min(page * 0.5).clamp(NARROWEST, WIDEST)
}

impl Panel {
    pub fn scale(self, s: &Settings) -> f32 {
        let percent = match self {
            Panel::Chat => s.chat_scale,
            Panel::Queue => s.queue_scale,
        };
        percent.clamp(*SCALES.start(), *SCALES.end()) as f32 / 100.
    }

    /// Makes what is in the panel larger or smaller by `steps` of 10 %; 0 is back to normal.
    pub fn change_scale(self, steps: i32) {
        let now = self.percent(&store::settings_snapshot()) as i32;
        // from 115 % the next ones are 110 and 120
        let next = if steps == 0 { 100 } else { (if steps < 0 { (now + 9) / 10 } else { now / 10 } + steps) * 10 };
        self.set_scale(next.max(0) as u32);
    }

    /// The size in percent, to the nearest one offered.
    pub fn set_scale(self, percent: u32) {
        let percent = percent.clamp(*SCALES.start(), *SCALES.end());
        store::update_settings(|s| match self {
            Panel::Chat => s.chat_scale = percent,
            Panel::Queue => s.queue_scale = percent,
        });
    }

    fn percent(self, s: &Settings) -> u32 {
        (self.scale(s) * 100.).round() as u32
    }

    pub fn floats(self, s: &Settings) -> bool {
        match self {
            Panel::Chat => s.chat_float,
            Panel::Queue => s.queue_float,
        }
    }

    pub fn place(self, s: &Settings) -> Place {
        let [right, top, w, h] = match self {
            Panel::Chat => s.chat_box,
            Panel::Queue => s.queue_box,
        };
        Place { right, top, w, h }
    }

    pub fn set_place(self, at: Place) {
        let at = [at.right.round(), at.top.round(), at.w.round(), at.h.round()];
        store::update_settings(|s| match self {
            Panel::Chat => s.chat_box = at,
            Panel::Queue => s.queue_box = at,
        });
    }
}

/// The live chat in fullscreen: whether the video has one, and whether it was shown or
/// hidden there. Without a choice only one that floats over the video stays.
#[derive(Clone, Copy, Default, PartialEq)]
struct FullscreenChat(bool, Option<bool>);

impl Global for FullscreenChat {}

pub fn fullscreen_chat(cx: &App) -> (bool, bool) {
    let FullscreenChat(has, shown) = cx.try_global::<FullscreenChat>().copied().unwrap_or_default();
    (has, has && shown.unwrap_or_else(|| Panel::Chat.floats(&store::settings_snapshot())))
}

pub fn offer_fullscreen_chat(has: bool, cx: &mut App) {
    let now = cx.try_global::<FullscreenChat>().copied().unwrap_or_default();
    if now.0 != has {
        cx.set_global(FullscreenChat(has, now.1));
    }
}

pub fn toggle_fullscreen_chat(cx: &mut App) {
    let (has, shown) = fullscreen_chat(cx);
    cx.set_global(FullscreenChat(has, Some(!shown)));
    cx.refresh_windows();
}

/// Where a floating panel is: px from the right and the top of the page, and its size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub right: f32,
    pub top: f32,
    pub w: f32,
    pub h: f32,
}

/// What of a panel is dragged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grip {
    /// the width of one beside the video
    Width,
    /// a floating one: all of it, or the edges to the left, to the right, below
    Move,
    Edges { left: bool, right: bool, bottom: bool },
}

impl Grip {
    pub fn cursor(self) -> CursorStyle {
        match self {
            Grip::Width => CursorStyle::ResizeLeftRight,
            Grip::Move => CursorStyle::ClosedHand,
            Grip::Edges { left: true, bottom: true, .. } => CursorStyle::ResizeUpRightDownLeft,
            Grip::Edges { right: true, bottom: true, .. } => CursorStyle::ResizeUpLeftDownRight,
            Grip::Edges { bottom: true, .. } => CursorStyle::ResizeUpDown,
            Grip::Edges { .. } => CursorStyle::ResizeLeftRight,
        }
    }
}

/// How small a floating panel gets.
const SMALLEST: (f32, f32) = (240., 180.);
/// The space it keeps to the edges of the page.
const AWAY: f32 = 8.;

impl Place {
    /// Kept inside a page of this size, which may have shrunk since.
    pub fn inside(self, (pw, ph): (f32, f32)) -> Place {
        let w = self.w.min(pw - 2. * AWAY).max(SMALLEST.0);
        let h = self.h.min(ph - 2. * AWAY).max(SMALLEST.1);
        Place { right: self.right.min(pw - AWAY - w).max(AWAY), top: self.top.min(ph - AWAY - h).max(AWAY), w, h }
    }

    /// After the pointer dragged `grip` by `dx`, `dy`; the other edges stay where they are.
    pub fn dragged(self, grip: Grip, dx: f32, dy: f32, page: (f32, f32)) -> Place {
        let Place { mut right, mut top, mut w, mut h } = self;
        match grip {
            Grip::Width => {}
            Grip::Move => {
                right -= dx;
                top += dy;
            }
            Grip::Edges { left, right: at_right, bottom } => {
                if left {
                    w = (w - dx).clamp(SMALLEST.0, (page.0 - AWAY - right).max(SMALLEST.0));
                }
                if at_right {
                    let edge = right + w;
                    w = (w + dx).clamp(SMALLEST.0, (edge - AWAY).max(SMALLEST.0));
                    right = edge - w;
                }
                if bottom {
                    h = (h + dy).clamp(SMALLEST.1, (page.1 - AWAY - top).max(SMALLEST.1));
                }
            }
        }
        Place { right, top, w, h }.inside(page)
    }
}

/// Draws `child` with everything that is measured in rem `scale` times as large.
pub fn scaled(scale: f32, child: impl IntoElement) -> Scaled {
    Scaled { scale, child: child.into_any_element() }
}

pub struct Scaled {
    scale: f32,
    child: AnyElement,
}

impl Scaled {
    fn within<R>(&mut self, window: &mut Window, f: impl FnOnce(&mut AnyElement, &mut Window) -> R) -> R {
        let rem = window.rem_size() * self.scale;
        window.with_rem_size(Some(rem), |window| f(&mut self.child, window))
    }
}

impl IntoElement for Scaled {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Scaled {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.within(window, |child, window| child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.within(window, |child, window| {
            child.prepaint(window, cx);
        })
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.within(window, |child, window| child.paint(window, cx))
    }
}

/// Fills a panel: the wheel with Ctrl, or two fingers pinched, over it change its size of
/// text, before the list under the pointer scrolls.
pub fn scale_by_wheel(panel: Panel) -> impl IntoElement {
    let step = move |by: f32, cx: &mut App| {
        // a touchpad sends many small ones
        thread_local!(static SO_FAR: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) });
        cx.stop_propagation();
        let sum = SO_FAR.get() + by;
        let steps = sum.trunc();
        SO_FAR.set(sum - steps);
        if steps != 0. {
            panel.change_scale(steps.signum() as i32);
            cx.refresh_windows();
        }
    };
    canvas(
        |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let over = hitbox.clone();
            window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
                if phase.capture() && ev.modifiers.control && over.should_handle_scroll(window) {
                    step(
                        match ev.delta {
                            ScrollDelta::Lines(d) => d.y.signum() * if d.y == 0. { 0. } else { 1. },
                            ScrollDelta::Pixels(d) => f32::from(d.y) / 40.,
                        },
                        cx,
                    );
                }
            });
            window.on_mouse_event(move |ev: &PinchEvent, phase, window, cx| {
                if phase.capture() && hitbox.should_handle_scroll(window) {
                    // the whole page, as anywhere else on it
                    let at = window.on_screen(ev.position);
                    page_zoom::closer(page_zoom::pinch_step(ev), at, true, window, cx);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// One more row in the panel's menu.
#[derive(Clone)]
pub struct Row {
    pub icon: &'static str,
    pub label: &'static str,
    pub act: Arc<dyn Fn(&mut Window, &mut App)>,
}

/// What the "⋮" menu offers for a panel as it is shown now.
pub struct Offer {
    pub panel: Panel,
    /// it has a width of its own: beside the video, or in fullscreen
    pub sizable: bool,
    /// a playlist in theater mode can be below the video too
    pub below: bool,
    pub rows: Vec<Row>,
    /// the chat shows only the top messages, and what changes that
    pub top_chat: Option<(bool, Arc<dyn Fn(bool, &mut App)>)>,
}

pub fn open_panel_menu(offer: Offer, pos: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let menu = cx.new(|cx| {
        let percent = cx.new(|cx| InputState::new(window, cx));
        let typed = cx.subscribe_in(&percent, window, |this: &mut PanelMenu, input, ev: &InputEvent, window, cx| {
            let value = typed_percent(&input.read(cx).value());
            match ev {
                // at once when it is one offered ("1" on the way to "150" isn't)
                InputEvent::Change if value.is_some_and(|v| SCALES.contains(&v)) => this.offer.panel.set_scale(value.unwrap_or(100)),
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    if let Some(v) = value {
                        this.offer.panel.set_scale(v);
                    }
                    this.show_percent(window, cx);
                }
                _ => return,
            }
            cx.refresh_windows();
        });
        PanelMenu { offer, percent, fresh: false, _typed: typed }
    });
    cx.set_global(MenuWindow(Some(window.window_handle())));
    cx.set_global(OpenMenu(Some((window.on_screen(pos), MenuContent::View(menu.into())))));
    cx.refresh_windows();
}

struct PanelMenu {
    offer: Offer,
    /// the size in percent, to be typed
    percent: Entity<InputState>,
    /// it was just clicked into
    fresh: bool,
    _typed: Subscription,
}

impl PanelMenu {
    fn show_percent(&self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.offer.panel.percent(&store::settings_snapshot()).to_string();
        if self.percent.read(cx).value().as_ref() != now {
            self.percent.update(cx, |input, cx| input.set_value(now, window, cx));
        }
    }
}

/// "115", "115 %".
fn typed_percent(text: &str) -> Option<u32> {
    text.trim().trim_end_matches('%').trim().parse().ok()
}

/// Changes the settings and draws everything with them.
fn choose(change: impl Fn(&mut Settings) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        store::update_settings(&change);
        cx.refresh_windows();
    }
}

impl Render for PanelMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // changed with the buttons, or with the wheel over the panel
        if !self.percent.read(cx).focus_handle(cx).is_focused(window) {
            self.show_percent(window, cx);
        }
        let p = pal(cx);
        let s = store::settings_snapshot();
        let panel = self.offer.panel;
        let floats = panel.floats(&s);
        let title = |text: &'static str| div().px_4().pt_2().pb_1p5().text_xs().text_color(p.text2).child(t(text));
        let choices = || div().mx_4().mb_1().flex().p(px(3.)).gap(px(2.)).rounded_lg().bg(p.chip);
        let choice = |id: &'static str, label: &'static str, on: bool| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .justify_center()
                .py_1()
                .px_2()
                .rounded_md()
                .cursor_pointer()
                .whitespace_nowrap()
                .when(on, |d| d.bg(p.accent).text_color(white()).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.text_color(p.text).hover(move |d| d.bg(p.hover)))
                .child(t(label))
        };
        let round = |id: &'static str, name: &str| {
            div().id(id).flex().flex_none().items_center().justify_center().size_7().rounded_full().cursor_pointer().bg(p.chip).hover(move |d| d.bg(p.hover)).child(icon(name).size_3p5().text_color(p.text))
        };

        let mut menu = div().w(rems(17.5)).text_sm().text_color(p.text).child(title("Position"));
        let float = move |s: &mut Settings, on: bool| match panel {
            Panel::Chat => s.chat_float = on,
            Panel::Queue => s.queue_float = on,
        };
        let below = self.offer.below;
        menu = menu.child(
            choices()
                .child(choice("sp-beside", "Beside", !floats && !(below && !s.theater_playlist_aside)).on_click(choose(move |s| {
                    float(s, false);
                    if below {
                        s.theater_playlist_aside = true;
                    }
                })))
                .when(below, |d| {
                    d.child(choice("sp-below", "Below", !floats && !s.theater_playlist_aside).on_click(choose(move |s| {
                        float(s, false);
                        s.theater_playlist_aside = false;
                    })))
                })
                .child(choice("sp-float", "Floating", floats).on_click(choose(move |s| float(s, true)))),
        );
        if self.offer.sizable && !floats && !(below && !s.theater_playlist_aside) {
            let width = |id: &'static str, label: &'static str, w: u32| choice(id, label, s.panel_width == w).on_click(choose(move |s| s.panel_width = w));
            menu = menu.child(title("Panel width")).child(
                choices().child(width("sp-small", "Small", SMALL as u32)).child(width("sp-normal", "Standard", 0)).child(width("sp-large", "Large", LARGE as u32)),
            );
        }
        let step = |by: i32| {
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                panel.change_scale(by);
                this.show_percent(window, cx);
                cx.refresh_windows();
            })
        };
        let percent = panel.percent(&s);
        menu = menu.child(title("Text and picture size")).child(
            div()
                .mx_4()
                .mb_2()
                .flex()
                .items_center()
                .gap_2()
                .child(round("sp-minus", "minus").on_click(step(-1)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .w(rems(4.))
                        .pl_1()
                        .pr_2()
                        .rounded_md()
                        .border_1()
                        .border_color(p.border)
                        .hover(move |d| d.border_color(p.text2))
                        // a click on the number is there to type another: all of it is
                        // selected, once the press has put the caret somewhere in it
                        .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                            this.fresh = !this.percent.read(cx).focus_handle(cx).is_focused(window);
                        }))
                        .capture_any_mouse_up(cx.listener(|this, _, window, cx| {
                            if std::mem::take(&mut this.fresh) {
                                cx.defer_in(window, |this, window, cx| this.percent.update(cx, |input, cx| input.select_all(window, cx)));
                            }
                        }))
                        .child(div().flex_1().min_w_0().child(Input::new(&self.percent).xsmall().appearance(false).text_align(TextAlign::Right)))
                        .child(div().flex_none().child("%")),
                )
                .child(round("sp-plus", "plus").on_click(step(1)))
                .child(div().flex_1())
                .when(percent != 100, |d| {
                    d.child(div().id("sp-reset").px_2().py_1().rounded_md().cursor_pointer().text_color(p.link).hover(move |d| d.bg(p.hover)).child(t("Reset")).on_click(step(0)))
                }),
        );
        if let Some((top, set)) = self.offer.top_chat.clone() {
            let show = |id: &'static str, label: &'static str, on: bool| {
                let set = set.clone();
                choice(id, label, top == on).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some((top, _)) = &mut this.offer.top_chat {
                        *top = on;
                    }
                    set(on, cx);
                    cx.notify();
                }))
            };
            menu = menu.child(title("Messages")).child(choices().mb_2().child(show("sp-top", "Top", true)).child(show("sp-all", "All", false)));
        }
        if !self.offer.rows.is_empty() {
            menu = menu.child(div().mx_2().my_1().h(px(1.)).bg(p.border));
        }
        for row in &self.offer.rows {
            let act = row.act.clone();
            menu = menu.child(
                div()
                    .id(row.label)
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .h_9()
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.hover))
                    .child(icon(row.icon).size_5().text_color(p.text))
                    .child(t(row.label))
                    .on_click(move |_, window, cx| {
                        cx.set_global(OpenMenu(None));
                        act(window, cx);
                        cx.refresh_windows();
                    }),
            );
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: (f32, f32) = (1500., 800.);

    #[::core::prelude::v1::test]
    fn a_floating_panel_stays_on_the_page() {
        let at = Place { right: 24., top: 24., w: 360., h: 500. };
        assert_eq!(at.inside(PAGE), at);
        // moved beyond the corners
        let far = at.dragged(Grip::Move, 5000., 5000., PAGE);
        assert_eq!((far.right, far.top, far.w, far.h), (AWAY, 800. - AWAY - 500., 360., 500.));
        assert_eq!(at.dragged(Grip::Move, -5000., -5000., PAGE).right, 1500. - AWAY - 360.);
        // on a smaller page it shrinks, but stays usable
        let small = at.inside((300., 200.));
        assert_eq!((small.right, small.top, small.w, small.h), (AWAY, AWAY, 284., 184.));
    }

    #[::core::prelude::v1::test]
    fn an_edge_moves_and_the_others_stay() {
        let at = Place { right: 100., top: 50., w: 400., h: 300. };
        let left = at.dragged(Grip::Edges { left: true, right: false, bottom: false }, -60., 9., PAGE);
        assert_eq!(left, Place { w: 460., ..at });
        let corner = at.dragged(Grip::Edges { left: false, right: true, bottom: true }, 40., 70., PAGE);
        assert_eq!(corner, Place { right: 60., w: 440., h: 370., ..at });
        // as small as it gets, the left edge still where it was
        let least = at.dragged(Grip::Edges { left: false, right: true, bottom: true }, -900., -900., PAGE);
        assert_eq!((least.right + least.w, least.w, least.h), (500., SMALLEST.0, SMALLEST.1));
    }

    #[::core::prelude::v1::test]
    fn a_typed_percent() {
        assert_eq!(["115", " 115 % ", "80%", "", "abc", "-5", "1.5"].map(typed_percent), [Some(115), Some(115), Some(80), None, None, None, None]);
    }

    #[::core::prelude::v1::test]
    fn a_width_leaves_room_for_the_video() {
        assert_eq!(fitting_width(NORMAL, 1536.), NORMAL);
        assert_eq!(fitting_width(900., 1200.), 600.);
        assert_eq!(fitting_width(10., 1200.), NARROWEST);
        let s = Settings::default();
        assert_eq!((chosen_width(&s), Panel::Chat.scale(&s), Panel::Queue.floats(&s)), (None, 1., false));
    }
}
