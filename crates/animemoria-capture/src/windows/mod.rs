mod audio;
mod convert;
mod desktop;
mod sessions;
mod video;

pub use audio::{APPLICATION_AUDIO, WindowsAudio};
pub use desktop::WindowsDesktop;
pub use video::WindowsVideo;

use windows::Win32::System::Com::CoIncrementMTAUsage;

use crate::CaptureError;

fn platform(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Platform(error.to_string())
}

#[expect(unsafe_code)]
fn keep_multithreaded_apartment() -> Result<(), CaptureError> {
    unsafe { CoIncrementMTAUsage() }
        .map(|_| ())
        .map_err(platform)
}
