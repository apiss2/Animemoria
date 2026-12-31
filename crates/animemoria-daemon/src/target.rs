use std::time::Duration;

use animemoria_core::{Playback, WindowState, resolve_target};

pub fn choose_target(
    windows: &[WindowState],
    locked: Option<u64>,
    current: Option<u64>,
    now: Duration,
) -> Option<u64> {
    let find = |id: Option<u64>| windows.iter().find(|window| Some(window.id) == id);
    let reported = windows.iter().any(|w| w.playback == Playback::Playing);
    let kept =
        find(current).filter(|w| w.playback == Playback::Playing || (w.audible && !reported));
    if let Some(window) = find(locked).or(kept) {
        return Some(window.id);
    }
    let topmost_last: Vec<WindowState> = windows.iter().rev().copied().collect();
    resolve_target(&topmost_last, None, now).map(|(id, _)| id)
}
