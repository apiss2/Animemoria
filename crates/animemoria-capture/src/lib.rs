mod audio;
mod event;
mod frame;
#[cfg(target_os = "macos")]
mod macos;
mod pixels;
mod platform;
mod playing;
mod processes;
mod surface;
#[cfg(windows)]
mod windows;

pub use audio::{LayoutError, interleave};
pub use event::{CaptureEvent, EventSink, FrameLimiter, SizeTracker};
pub use frame::{FramePlan, FramePlanner, counter_to_time, pack_nv12, ticks_to_time};
#[cfg(target_os = "macos")]
pub use macos::{APPLICATION_AUDIO, MacAudio, MacDesktop, MacVideo};
pub use pixels::{Plane, pack_rows};
pub use platform::{
    AudioSource, CaptureError, CaptureSession, Desktop, VideoSource, WindowGeometry, WindowInfo,
};
pub use playing::{RecentPids, application_processes, audio_output_pids};
pub use processes::{Process, owners_of};
pub use surface::{Content, frontmost, full_rect, resize_target};
#[cfg(windows)]
pub use windows::{APPLICATION_AUDIO, WindowsAudio, WindowsDesktop, WindowsVideo};
