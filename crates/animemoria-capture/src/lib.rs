#[cfg(any(target_os = "macos", test))]
mod access;
#[cfg(any(target_os = "macos", test))]
mod audio;
mod event;
mod frame;
#[cfg(target_os = "macos")]
mod macos;
mod platform;
#[cfg(any(target_os = "macos", test))]
mod playing;
mod processes;
#[cfg(any(target_os = "macos", test))]
mod surface;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

pub use event::{CaptureEvent, EventSink};
#[cfg(target_os = "macos")]
pub use macos::{APPLICATION_AUDIO, MacAudio, MacDesktop, MacVideo};
pub use platform::{
    AudioSource, CaptureError, CaptureSession, Desktop, VideoSource, WindowGeometry, WindowInfo,
};
#[cfg(windows)]
pub use windows::{APPLICATION_AUDIO, WindowsAudio, WindowsDesktop, WindowsVideo};

#[cfg(target_os = "macos")]
pub(crate) use access::ScreenAccess;
#[cfg(target_os = "macos")]
pub(crate) use audio::interleave;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) use frame::{FramePlan, FramePlanner, counter_to_time};
#[cfg(target_os = "macos")]
pub(crate) use frame::{Plane, pack_rows};
#[cfg(windows)]
pub(crate) use frame::{pack_nv12, ticks_to_time};
#[cfg(target_os = "macos")]
pub(crate) use playing::{RecentPids, application_processes, audio_output_pids};
#[cfg(any(windows, target_os = "macos"))]
pub(crate) use processes::{Process, owners_of};
#[cfg(target_os = "macos")]
pub(crate) use surface::{Content, capturable, full_rect, mark, resize_target};
