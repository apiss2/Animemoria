use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playback {
    Unknown,
    Playing,
    StoppedAt(Duration),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    pub id: u64,
    pub playback: Playback,
    pub audible: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Locked,
    Playback,
    Audio,
    Focus,
}

pub fn resolve_target(
    windows: &[WindowState],
    locked: Option<u64>,
    now: Duration,
) -> Option<(u64, Reason)> {
    const RECENTLY: Duration = Duration::from_secs(5 * 60);
    let locked = windows.iter().find(|w| Some(w.id) == locked);
    let played = windows
        .iter()
        .filter_map(|w| match w.playback {
            Playback::Playing => Some((Duration::ZERO, w)),
            Playback::StoppedAt(at) => Some((now.saturating_sub(at), w)),
            Playback::Unknown => None,
        })
        .filter(|(age, _)| *age <= RECENTLY)
        .min_by_key(|(age, w)| (*age, !w.active))
        .map(|(_, w)| w);
    let audible = windows
        .iter()
        .filter(|w| w.audible)
        .max_by_key(|w| w.active);
    let active = windows.iter().find(|w| w.active);
    [
        (locked, Reason::Locked),
        (played, Reason::Playback),
        (audible, Reason::Audio),
        (active, Reason::Focus),
    ]
    .into_iter()
    .find_map(|(window, reason)| window.map(|w| (w.id, reason)))
}
