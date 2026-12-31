use animemoria_daemon::{MediaSession, MediaSessions};

pub struct NoMedia;

impl MediaSessions for NoMedia {
    fn sessions(&self) -> Vec<MediaSession> {
        Vec::new()
    }
}
