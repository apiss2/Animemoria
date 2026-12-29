mod audio;
mod event;
mod pixels;
mod platform;
#[cfg(windows)]
mod windows;

pub use audio::{LayoutError, interleave};
pub use event::{CaptureEvent, EventSink, FrameLimiter, SizeTracker};
pub use pixels::{Plane, pack_rows};
pub use platform::{
    AudioSource, CaptureError, CaptureSession, Desktop, VideoSource, WindowGeometry, WindowInfo,
};
#[cfg(windows)]
pub use windows::{APPLICATION_AUDIO, WindowsAudio, WindowsDesktop, WindowsVideo};
