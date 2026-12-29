use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSession {
    pub title: String,
    pub artist: String,
    pub position: Option<Duration>,
    pub playing: bool,
}

pub trait MediaSessions: Send {
    fn sessions(&self) -> Vec<MediaSession>;
}
