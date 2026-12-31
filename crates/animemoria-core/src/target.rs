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
