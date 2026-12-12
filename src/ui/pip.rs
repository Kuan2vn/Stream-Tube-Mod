//! Picture-in-picture: the player in a small always-on-top window that stays
//! visible over other apps.
use crate::player::controller::{KeyboardFeedback, Player, player};
use crate::player::view::PlayerView;
use crate::ui::*;

#[derive(Default)]
pub struct PipWindow(Option<(AnyWindowHandle, Entity<Player>)>);
impl Global for PipWindow {}

pub struct PipView {
    view: Entity<PlayerView>,
    player: Entity<Player>,
    focus: FocusHandle,
    last_size_save: std::time::Instant,
    _bounds_sub: gpui_kit::Subscription,
}

const PIP_DEFAULT_W: f32 = 480.0;
const PIP_DEFAULT_H: f32 = 270.0;
const PIP_MIN_DIM: f32 = 144.0;
const PIP_MAX_W: f32 = 1600.0;
const PIP_MAX_H: f32 = 900.0;

pub(crate) fn video_aspect(video_size: (f64, f64)) -> f32 {
    if video_size.0 > 1.0 && video_size.1 > 1.0 {
        let r = (video_size.0 / video_size.1) as f32;
        if r.is_finite() {
            return r.clamp(0.4, 3.2);
        }
    }
    16.0 / 9.0
}

fn pip_bounds_for_aspect(saved_w: f32, aspect: f32, max_w: f32, max_h: f32) -> ((f32, f32), (f32, f32)) {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 16.0 / 9.0 };
    let (min_w, min_h) = if aspect >= 1.0 {
        let min_h = 144.0_f32;
        ((min_h * aspect).round().max(200.0), min_h)
    } else {
        let min_w = 180.0_f32;
        (min_w, (min_w / aspect).round().max(180.0))
    };
    let eff_max_w = PIP_MAX_W.min(max_w).min(PIP_MAX_H.min(max_h) * aspect).max(min_w);
    let w = saved_w.clamp(min_w, eff_max_w).round();
    let h = (w / aspect).round().max(min_h);
    ((w, h), (min_w, min_h))
}

fn load_pip_size() -> (f32, f32) {
    crate::store::kv_get("pip_size")
        .and_then(|s| {
            let mut it = s.split(',').filter_map(|x| x.parse::<f32>().ok());
            match (it.next(), it.next(), it.next()) {
                (Some(w), Some(h), None) if w.is_finite() && h.is_finite() => {
                    Some((w.clamp(PIP_MIN_DIM, PIP_MAX_W), h.clamp(PIP_MIN_DIM, PIP_MAX_H)))
                }
                _ => None,
            }
        })
        .unwrap_or((PIP_DEFAULT_W, PIP_DEFAULT_H))
}

fn save_pip_size(w: f32, h: f32) {
    if !w.is_finite() || !h.is_finite() || w < PIP_MIN_DIM || h < PIP_MIN_DIM {
        return;
    }
    let w = w.clamp(PIP_MIN_DIM, PIP_MAX_W);
    let h = h.clamp(PIP_MIN_DIM, PIP_MAX_H);
    crate::store::kv_set("pip_size", &format!("{w:.0},{h:.0}"));
}

pub fn handle(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<PipWindow>().and_then(|p| p.0.as_ref().map(|(handle, _)| *handle))
}

/// The main app window: any open window that isn't the picture-in-picture one.
/// Works while the app is minimized, hidden to the tray or behind another app,
/// when `cx.active_window()` is `None`.
pub fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    let pip = handle(cx);
    cx.windows().into_iter().find(|w| Some(*w) != pip)
}

pub(crate) fn owner(cx: &App) -> Option<Entity<Player>> {
    cx.try_global::<PipWindow>().and_then(|p| p.0.as_ref().map(|(_, player)| player.clone()))
}

pub fn open(cx: &mut App) {
    let active = player(cx);
    if let Some(h) = handle(cx) {
        if owner(cx).as_ref() == Some(&active) {
            if h.update(cx, |_, window, _| window.activate_window()).is_ok() { return; }
        } else {
            let _ = h.update(cx, |_, window, cx| close(window, cx));
        }
    }
    let aspect = video_aspect(active.read(cx).video_size);
    let (saved_w, _) = load_pip_size();
    let (max_w, max_h) = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            ((f32::from(b.size.width) - 48.0).max(200.0), (f32::from(b.size.height) - 96.0).max(PIP_MIN_DIM))
        })
        .unwrap_or((PIP_MAX_W, PIP_MAX_H));
    let ((w, h), (min_w, min_h)) = pip_bounds_for_aspect(saved_w, aspect, max_w, max_h);
    let size = size(px(w), px(h));
    let origin = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            point(
                b.origin.x + b.size.width - size.width - px(24.),
                b.origin.y + b.size.height - size.height - px(72.),
            )
        })
        .unwrap_or(point(px(80.), px(80.)));
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size))),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(gpui_kit::size(px(min_w), px(min_h))),
        // never the active window on macOS (see focus), which GPUI otherwise limits to ~30 fps
        inactive_frame_interval: None,
        // no 30 fps cap in the "power-saver" profile either (see main.rs)
        low_power_frame_interval: None,
        ..Default::default()
    };
    let res = gpui_kit::open_window(opts, cx, |window, cx| {
        let pl = active.clone();
        let view = cx.new(|cx| {
            let mut v = PlayerView::new(pl.clone(), false, cx);
            v.pip = true;
            v
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.new(|cx| {
            let _bounds_sub = cx.observe_window_bounds(window, |this: &mut PipView, window, _| {
                if this.last_size_save.elapsed() > std::time::Duration::from_millis(500) {
                    this.last_size_save = std::time::Instant::now();
                    let vp = window.viewport_size();
                    save_pip_size(vp.width.into(), vp.height.into());
                }
            });
            PipView {
                view,
                player: pl,
                focus,
                last_size_save: std::time::Instant::now(),
                _bounds_sub,
            }
        })
    });
    match res {
        Ok((h, _)) => {
            cx.set_global(PipWindow(Some((h, active.clone()))));
            active.update(cx, |p, cx| p.set_in_pip(true, cx));
            let _ = h.update(cx, |_, window, cx| {
                crate::idle_inhibit::set_pip_window(cx, Some(window));
            });
        }
        Err(e) => toast(cx, crate::ui::friendly_error(&e.to_string())),
    }
    cx.refresh_windows();
}

pub fn close(window: &mut Window, cx: &mut App) {
    let vp = window.viewport_size();
    save_pip_size(vp.width.into(), vp.height.into());
    clear(cx);
    window.remove_window();
    cx.refresh_windows();
}

fn clear(cx: &mut App) {
    let previous = owner(cx);
    cx.set_global(PipWindow(None));
    crate::idle_inhibit::set_pip_window(cx, None);
    if let Some(previous) = previous {
        previous.update(cx, |p, cx| p.set_in_pip(false, cx));
    }
    player(cx).update(cx, |p, cx| p.refresh_idle_guard(cx));
}

/// Starts moving the window under the pointer, as if its title bar was pressed.
/// GPUI's Windows backend has no `start_window_move`, so Windows asks the
/// system directly. The request is posted, not sent: the system's move loop
/// must start from the message loop, not inside this event handler (it calls
/// back into GPUI, which is busy handling the event).
pub(crate) fn begin_window_move(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[repr(C)]
        struct Pt {
            x: i32,
            y: i32,
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ReleaseCapture() -> i32;
            fn GetCursorPos(p: *mut Pt) -> i32;
            fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        }
        const WM_NCLBUTTONDOWN: u32 = 0x00A1;
        const HTCAPTION: usize = 2;
        if let Ok(h) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                // SAFETY: plain Win32 calls on a live window owned by this process
                unsafe {
                    let mut p = Pt { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    let lparam = ((p.y as u16 as isize) << 16) | (p.x as u16 as isize);
                    ReleaseCapture();
                    PostMessageW(w.hwnd.get(), WM_NCLBUTTONDOWN, HTCAPTION, lparam);
                }
            }
        }
    }
    #[cfg(not(windows))]
    window.start_window_move();
}

/// The PiP window was closed some other way (e.g. Alt+F4): forget it so the
/// main window shows the video again.
pub fn window_closed(id: WindowId, cx: &mut App) {
    if handle(cx).is_some_and(|h| h.window_id() == id) {
        clear(cx);
        cx.refresh_windows();
    }
}

/// What the main window shows where the player sits: the video, or while
/// the PiP window plays it, a placeholder (like YouTube) so the picture
/// isn't drawn twice.
pub(super) fn main_surface(view: &Entity<PlayerView>, cx: &App) -> super::slot::SlotFollower {
    let content = if handle(cx).is_some() {
        placeholder().into_any_element()
    } else {
        view.clone().into_any_element()
    };
    super::slot::SlotFollower::new(cx, content)
}

fn placeholder() -> impl IntoElement {
    div()
        .size_full()
        .bg(black())
        .text_color(white())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .child(icon("picture-in-picture").size_8().text_color(white()))
        .child(crate::i18n::t("Playing in picture-in-picture").to_string())
        .child(
            div()
                .id("return-from-pip")
                .px_4()
                .py_2()
                .rounded_full()
                .bg(hsla(0., 0., 1., 0.15))
                .hover(|s| s.bg(hsla(0., 0., 1., 0.25)))
                .cursor_pointer()
                .text_sm()
                .child(crate::i18n::t("Return to player").to_string())
                .on_click(|_, _, cx| {
                    if let Some(h) = handle(cx) {
                        let _ = h.update(cx, |_, window, cx| close(window, cx));
                    }
                }),
        )
}

impl PipView {
    /// The main window's playback keys, for when the PiP window has the focus.
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = &ev.keystroke.modifiers;
        if m.control || m.platform || m.alt {
            return;
        }
        let k = super::app::shortcut_key(&ev.keystroke.key);
        if k == "escape" {
            close(window, cx);
            return;
        }
        let key = match ev.keystroke.key_char.as_deref() {
            Some(c @ ("-" | "+" | "<" | ">")) => c,
            _ => k,
        };
        let step = crate::store::settings_snapshot().seek_step;
        let handled = self.player.update(cx, |pl, cx| {
            if pl.video.is_none() {
                return false;
            }
            match (key, m.shift) {
                ("space", _) | ("k", false) => {
                    if !ev.is_held {
                        pl.toggle_pause_with_feedback(cx);
                    }
                }
                ("j", false) => pl.seek_by_with_feedback(-10.0, cx),
                ("l", false) => pl.seek_by_with_feedback(10.0, cx),
                ("left" | "right", _) => pl.seek_by_with_feedback(if key == "left" { -step } else { step }, cx),
                ("up" | "down", _) => {
                    pl.set_volume(pl.volume + if key == "up" { 5.0 } else { -5.0 });
                    pl.show_keyboard_feedback(KeyboardFeedback::Volume(pl.volume), cx);
                }
                ("m", false) => pl.toggle_mute_with_feedback(cx),
                ("," | "." | "=", true) | ("<" | ">" | "-" | "+", _) => {
                    pl.step_speed_with_feedback(matches!(key, "." | "=" | ">" | "+"), cx);
                }
                _ => return false,
            }
            cx.notify();
            true
        });
        if handled {
            cx.stop_propagation();
        }
    }
}

impl Render for PipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the player's right-click menu opens here, at the pointer (#280)
        let menu = crate::ui::app::menu_element(window, cx);
        div()
            .id("pip")
            .group("pip")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)))
            .relative()
            .size_full()
            .bg(black())
            .child(self.view.clone())
            // top strip: drag to move, close button
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .invisible()
                    .group_hover("pip", |s| s.visible())
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(hsla(0., 0., 0., 0.6), 0.),
                        linear_color_stop(hsla(0., 0., 0., 0.), 1.),
                    ))
                    .child(
                        div()
                            .id("pip-drag")
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(
                        div()
                            .id("pip-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .cursor_pointer()
                            .hover(|s| s.bg(hsla(0., 0., 1., 0.15)))
                            .child(icon("x").size_4().text_color(white()))
                            .on_click(|_, window, cx| {
                                cx.stop_propagation();
                                close(window, cx);
                            }),
                    ),
            )
            .children(menu)
    }
}

#[cfg(test)]
mod pip_aspect_tests {
    use super::{pip_bounds_for_aspect, video_aspect};

    #[test]
    fn opens_at_original_video_aspect_ratio() {
        assert!((video_aspect((1920.0, 1080.0)) - 16.0 / 9.0).abs() < 0.001);
        assert!((video_aspect((1440.0, 1080.0)) - 4.0 / 3.0).abs() < 0.001);
        assert!((video_aspect((1080.0, 1920.0)) - 9.0 / 16.0).abs() < 0.001);
        // Uninitialized fallback
        assert!((video_aspect((0.0, 0.0)) - 16.0 / 9.0).abs() < 0.001);

        let ((w, h), (mw, mh)) = pip_bounds_for_aspect(480.0, 4.0 / 3.0, 1600.0, 900.0);
        assert_eq!((w, h), (480.0, 360.0));
        assert_eq!((mw, mh), (200.0, 144.0));

        let ((wv, hv), (mwv, mhv)) = pip_bounds_for_aspect(360.0, 9.0 / 16.0, 1600.0, 900.0);
        assert_eq!((wv, hv), (360.0, 640.0));
        assert_eq!((mwv, mhv), (180.0, 320.0));
    }
}
