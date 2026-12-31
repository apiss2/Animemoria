use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSession {
    pub title: String,
    pub artist: String,
    pub position: Option<Duration>,
    pub playing: bool,
}

const NANOS_PER_TICK: u64 = 100;

pub fn timeline_position(ticks: i64) -> Option<Duration> {
    let ticks = u64::try_from(ticks).ok()?;
    Some(Duration::from_nanos(ticks.saturating_mul(NANOS_PER_TICK)))
}

pub trait MediaSessions: Send {
    fn sessions(&self) -> Vec<MediaSession>;
}
