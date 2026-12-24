//! Sleep timer: pauses every tab after a while, or when the current video ends.
//! Nothing runs while it is off.
use crate::i18n::{t, tf};
use crate::player::controller::{Player, tab_players};
use gpui_kit::*;
use std::time::{Duration, Instant};

/// The choices in the player's menu, in minutes.
pub const MINUTES: [u64; 6] = [15, 30, 45, 60, 90, 120];
const FADE_STEPS: u32 = 24;
const FADE_STEP: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sleep {
    #[default]
    Off,
    At(Instant),
    EndOfVideo,
}

#[derive(Default)]
struct Timer {
    sleep: Sleep,
    /// tells a timer that was changed or turned off meanwhile that it is over
    serial: u64,
}

impl Global for Timer {}

pub fn current(cx: &App) -> Sleep {
    cx.try_global::<Timer>().map(|t| t.sleep).unwrap_or_default()
}

/// What the menu shows: "Off", "End of video" or the time left.
pub fn label(sleep: Sleep) -> String {
    match sleep {
        Sleep::Off => t("Off").into(),
        Sleep::EndOfVideo => t("End of video").into(),
        Sleep::At(at) => tf!("{0} min", minutes_left(at.saturating_duration_since(Instant::now()))),
    }
}

/// Rounded up: a timer just set to 30 minutes reads 30, and the last minute 1.
fn minutes_left(left: Duration) -> u64 {
    left.as_secs().div_ceil(60).max(1)
}

fn set(sleep: Sleep, cx: &mut App) -> u64 {
    let timer = cx.default_global::<Timer>();
    timer.sleep = sleep;
    timer.serial += 1;
    timer.serial
}

pub fn turn_off(cx: &mut App) {
    set(Sleep::Off, cx);
}

pub fn at_end_of_video(cx: &mut App) {
    set(Sleep::EndOfVideo, cx);
}

pub fn in_minutes(minutes: u64, cx: &mut App) {
    let wait = Duration::from_secs(minutes * 60);
    let serial = set(Sleep::At(Instant::now() + wait), cx);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        fall_asleep(serial, cx).await;
    })
    .detach();
}

/// Playback of this video is over: whether it should stop here. Asked once.
pub fn take_end_of_video(cx: &mut App) -> bool {
    let ends = current(cx) == Sleep::EndOfVideo;
    if ends {
        set(Sleep::Off, cx);
    }
    ends
}

/// Turns the sound down over a few seconds, then pauses and puts the volume back.
async fn fall_asleep(serial: u64, cx: &mut AsyncApp) {
    let on = |cx: &mut AsyncApp| cx.update(|cx| cx.try_global::<Timer>().is_some_and(|t| t.serial == serial));
    if !on(cx) {
        return;
    }
    let playing: Vec<(Entity<Player>, f64)> = cx.update(|cx| {
        tab_players(cx).into_iter().filter(|p| p.read(cx).video.is_some() && !p.read(cx).paused).map(|p| { let v = p.read(cx).volume; (p, v) }).collect()
    });
    let volume = |share: f64, cx: &mut AsyncApp| {
        cx.update(|cx| {
            for (player, full) in &playing {
                if let Some(mpv) = player.read(cx).mpv() {
                    mpv.set_f64("volume", full * share);
                }
            }
        })
    };
    let mut slept = true;
    for step in 1..=FADE_STEPS {
        volume(1.0 - step as f64 / FADE_STEPS as f64, cx);
        cx.background_executor().timer(FADE_STEP).await;
        if !on(cx) {
            // turned off or set again while it faded
            slept = false;
            break;
        }
    }
    if slept {
        cx.update(|cx| {
            for (player, _) in &playing {
                player.update(cx, |p, cx| p.set_paused(true, cx));
            }
            set(Sleep::Off, cx);
            crate::ui::toast(cx, t("Sleep timer: playback paused"));
        });
    }
    volume(1.0, cx);
}

#[cfg(test)]
mod tests {
    use super::minutes_left;
    use std::time::Duration;

    #[test]
    fn the_time_left_is_rounded_up() {
        assert_eq!(minutes_left(Duration::from_secs(30 * 60)), 30);
        assert_eq!(minutes_left(Duration::from_secs(29 * 60 + 1)), 30);
        assert_eq!(minutes_left(Duration::from_secs(5)), 1);
        assert_eq!(minutes_left(Duration::ZERO), 1);
    }
}
