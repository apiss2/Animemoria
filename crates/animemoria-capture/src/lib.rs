mod audio;
mod event;
mod frame;
mod pixels;
mod platform;
mod processes;
#[cfg(windows)]
mod windows;

pub use audio::{LayoutError, interleave};
pub use event::{CaptureEvent, EventSink, FrameLimiter, SizeTracker};
pub use frame::{FramePlan, FramePlanner, counter_to_time, pack_nv12, ticks_to_time};
pub use pixels::{Plane, pack_rows};
pub use platform::{
    AudioSource, CaptureError, CaptureSession, Desktop, VideoSource, WindowGeometry, WindowInfo,
};
pub use processes::{Process, owners_of};
#[cfg(windows)]
pub use windows::{APPLICATION_AUDIO, WindowsAudio, WindowsDesktop, WindowsVideo};
