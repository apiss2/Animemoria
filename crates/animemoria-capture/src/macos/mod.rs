mod audio;
mod desktop;
mod pixels;
mod session;
mod video;

use animemoria_media::AudioFormat;
use screencapturekit::prelude::*;

pub use audio::MacAudio;
pub use desktop::MacDesktop;
pub use video::MacVideo;

use crate::CaptureError;

pub const APPLICATION_AUDIO: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 2,
};

fn platform(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Platform(error.to_string())
}

fn shareable() -> Result<SCShareableContent, CaptureError> {
    SCShareableContent::create()
        .with_exclude_desktop_windows(true)
        .with_on_screen_windows_only(false)
        .get()
        .map_err(platform)
}

fn find(window: u64) -> Result<SCWindow, CaptureError> {
    shareable()?
        .windows()
        .into_iter()
        .find(|candidate| u64::from(candidate.window_id()) == window)
        .ok_or(CaptureError::WindowNotFound)
}
