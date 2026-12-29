use std::thread;
use std::time::Duration;

use animemoria_daemon::{MediaSession, MediaSessions};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

const TICKS_PER_SECOND: u64 = 10_000_000;

pub struct SystemMedia;

impl MediaSessions for SystemMedia {
    fn sessions(&self) -> Vec<MediaSession> {
        match thread::spawn(query).join() {
            Ok(Ok(sessions)) => sessions,
            Ok(Err(error)) => {
                tracing::warn!(%error, "media information cannot be read");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }
}

fn query() -> windows::core::Result<Vec<MediaSession>> {
    let sessions = Manager::RequestAsync()?.join()?.GetSessions()?;
    Ok(sessions
        .into_iter()
        .filter_map(|session| describe(&session).ok())
        .collect())
}

fn describe(session: &Session) -> windows::core::Result<MediaSession> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let status = session.GetPlaybackInfo()?.PlaybackStatus()?;
    let position = session
        .GetTimelineProperties()
        .and_then(|timeline| timeline.Position())
        .ok()
        .and_then(|position| u64::try_from(position.Duration).ok())
        .map(|ticks| Duration::from_nanos(ticks.saturating_mul(1_000_000_000 / TICKS_PER_SECOND)));
    Ok(MediaSession {
        title: properties.Title()?.to_string_lossy(),
        artist: properties.Artist()?.to_string_lossy(),
        position,
        playing: status == Status::Playing,
    })
}
