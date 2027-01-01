use std::time::Duration;

use animemoria_core::{PixelRect, Playback, WindowState};
use thiserror::Error;

use crate::EventSink;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum CaptureError {
    #[error("window no longer exists")]
    WindowNotFound,
    #[error("capture failed: {0}")]
    Platform(String),
    #[error("画面収録の許可がありません")]
    PermissionDenied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub process_id: u32,
    pub browser: bool,
    pub active: bool,
    pub audible: bool,
}

impl WindowInfo {
    pub fn state(&self, playback: Playback) -> WindowState {
        WindowState {
            id: self.id,
            playback,
            audible: self.audible,
            active: self.active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    pub client: PixelRect,
    pub viewport: Option<PixelRect>,
}

pub trait Desktop {
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    fn geometry(&self, window: u64) -> Result<WindowGeometry, CaptureError>;
    fn now(&self) -> Result<Duration, CaptureError>;
    fn retry_access(&self) {}
}

pub trait CaptureSession {
    fn stop(self: Box<Self>) -> Result<(), CaptureError>;
}

pub trait VideoSource {
    fn start(&self, window: u64, sink: EventSink) -> Result<Box<dyn CaptureSession>, CaptureError>;
}

pub trait AudioSource {
    fn start(
        &self,
        process_id: u32,
        sink: EventSink,
    ) -> Result<Box<dyn CaptureSession>, CaptureError>;
}
