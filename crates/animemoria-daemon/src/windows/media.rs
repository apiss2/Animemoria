use std::thread;
use std::time::Duration;

use animemoria_daemon::{MediaSession, MediaSessions};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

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
    let (title, artist) = names(session)?;
    Ok(MediaSession {
        title,
        artist,
        position: position(session),
        playing: playing(session)?,
    })
}

fn names(session: &Session) -> windows::core::Result<(String, String)> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    Ok((
        properties.Title()?.to_string_lossy(),
        properties.Artist()?.to_string_lossy(),
    ))
}

fn playing(session: &Session) -> windows::core::Result<bool> {
    Ok(session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing)
}

fn position(session: &Session) -> Option<Duration> {
    let position = session.GetTimelineProperties().and_then(|t| t.Position());
    timeline_position(position.ok()?.Duration)
}

fn timeline_position(ticks: i64) -> Option<Duration> {
    const NANOS_PER_TICK: u64 = 100;
    let ticks = u64::try_from(ticks).ok()?;
    Some(Duration::from_nanos(ticks.saturating_mul(NANOS_PER_TICK)))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::timeline_position;

    #[test]
    fn turns_timeline_ticks_into_a_position() {
        assert_eq!(timeline_position(-1), None);
        assert_eq!(timeline_position(0), Some(Duration::ZERO));
        assert_eq!(
            timeline_position(12_345_678),
            Some(Duration::from_nanos(1_234_567_800))
        );
        assert_eq!(
            timeline_position(i64::MAX),
            Some(Duration::from_nanos(u64::MAX))
        );
    }
}
