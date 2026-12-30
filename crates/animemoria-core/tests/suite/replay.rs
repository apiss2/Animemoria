use std::time::Duration;

use animemoria_core::{DEFAULT_HOLD, Replay, ReplayCommand, ReplayEvent, ReplayState};

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn start(window: u64) -> ReplayCommand {
    ReplayCommand::Start { window }
}

fn release(window: u64) -> ReplayCommand {
    ReplayCommand::Release { window }
}

fn paused_at(seconds: u64) -> Replay {
    let mut replay = Replay::new(DEFAULT_HOLD);
    replay.handle(ReplayEvent::Playing { window: 1 });
    replay.handle(ReplayEvent::Paused {
        window: 1,
        at: at(seconds),
    });
    replay
}

#[test]
fn starts_once_and_switches_windows() {
    let mut replay = Replay::new(DEFAULT_HOLD);
    let playing = |window| ReplayEvent::Playing { window };
    assert_eq!(replay.window(), None);
    assert_eq!(replay.handle(playing(1)), [start(1)]);
    assert_eq!(replay.handle(playing(1)), []);
    assert_eq!(replay.handle(playing(2)), [release(1), start(2)]);
    assert_eq!(replay.state(), ReplayState::Running { window: 2 });
}

#[test]
fn holds_for_five_minutes_after_pausing() {
    let mut replay = paused_at(10);
    assert_eq!(replay.handle(ReplayEvent::Tick { at: at(309) }), []);
    assert_eq!(replay.window(), Some(1));
    assert_eq!(
        replay.handle(ReplayEvent::Tick { at: at(310) }),
        [release(1)]
    );
    assert_eq!(replay.state(), ReplayState::Idle);
    assert_eq!(replay.handle(ReplayEvent::Tick { at: at(999) }), []);
}

#[test]
fn resumes_without_restarting_and_counts_the_next_pause_anew() {
    let mut replay = paused_at(10);
    assert_eq!(replay.handle(ReplayEvent::Playing { window: 1 }), []);
    assert_eq!(replay.handle(ReplayEvent::Tick { at: at(9_999) }), []);
    replay.handle(ReplayEvent::Paused {
        window: 1,
        at: at(400),
    });
    replay.handle(ReplayEvent::Paused {
        window: 1,
        at: at(500),
    });
    assert_eq!(
        replay.handle(ReplayEvent::Tick { at: at(700) }),
        [release(1)]
    );
}

#[test]
fn ignores_other_windows_and_releases_a_closed_one() {
    let mut replay = paused_at(10);
    assert_eq!(replay.handle(ReplayEvent::Closed { window: 2 }), []);
    assert_eq!(
        replay.handle(ReplayEvent::Paused {
            window: 2,
            at: at(1)
        }),
        []
    );
    assert_eq!(
        replay.handle(ReplayEvent::Closed { window: 1 }),
        [release(1)]
    );
    assert_eq!(replay.handle(ReplayEvent::Closed { window: 1 }), []);
}
