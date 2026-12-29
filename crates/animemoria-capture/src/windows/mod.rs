mod audio;
mod desktop;
mod video;

pub use audio::{APPLICATION_AUDIO, WindowsAudio};
pub use desktop::WindowsDesktop;
pub use video::WindowsVideo;

use crate::CaptureError;

fn platform(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Platform(error.to_string())
}
