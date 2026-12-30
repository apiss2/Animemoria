use std::time::Duration;

use animemoria_core::{Playback, Reason, WindowState, resolve_target};

const NOW: Duration = Duration::from_secs(1_000);

fn window(id: u64) -> WindowState {
    WindowState {
        id,
        playback: Playback::Unknown,
        audible: false,
        active: false,
    }
}

fn stopped(seconds_ago: u64) -> Playback {
    Playback::StoppedAt(NOW - Duration::from_secs(seconds_ago))
}

fn all_kinds() -> Vec<WindowState> {
    vec![
        WindowState {
            active: true,
            ..window(1)
        },
        WindowState {
            audible: true,
            ..window(2)
        },
        WindowState {
            playback: Playback::Playing,
            ..window(3)
        },
        window(4),
    ]
}

#[test]
fn prefers_lock_then_playback_then_audio_then_focus() {
    let mut windows = all_kinds();
    let resolve = |w: &[WindowState], lock| resolve_target(w, lock, NOW);
    assert_eq!(resolve(&windows, Some(4)), Some((4, Reason::Locked)));
    assert_eq!(resolve(&windows, Some(9)), Some((3, Reason::Playback)));
    windows.remove(2);
    assert_eq!(resolve(&windows, None), Some((2, Reason::Audio)));
    windows.remove(1);
    assert_eq!(resolve(&windows, None), Some((1, Reason::Focus)));
    windows.remove(0);
    assert_eq!(resolve(&windows, None), None);
}

#[test]
fn remembers_playback_for_five_minutes() {
    let windows = |ago| {
        [WindowState {
            playback: stopped(ago),
            ..window(1)
        }]
    };
    assert_eq!(
        resolve_target(&windows(300), None, NOW),
        Some((1, Reason::Playback))
    );
    assert_eq!(resolve_target(&windows(301), None, NOW), None);
}

#[test]
fn chooses_the_latest_playback_and_breaks_ties_by_focus() {
    let playing = |id, playback, active| WindowState {
        playback,
        active,
        ..window(id)
    };
    let pick = |w: &[WindowState]| resolve_target(w, None, NOW).unwrap().0;
    assert_eq!(
        pick(&[
            playing(1, stopped(10), true),
            playing(2, Playback::Playing, false)
        ]),
        2
    );
    assert_eq!(
        pick(&[
            playing(1, stopped(10), false),
            playing(2, stopped(5), false)
        ]),
        2
    );
    assert_eq!(
        pick(&[
            playing(1, Playback::Playing, true),
            playing(2, Playback::Playing, false)
        ]),
        1
    );
}
