use animemoria_core::PixelRect;
use thiserror::Error;

use crate::EventSink;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum CaptureError {
    #[error("window no longer exists")]
    WindowNotFound,
    #[error("capture failed: {0}")]
    Platform(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub process_id: u32,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    pub client: PixelRect,
    pub viewport: Option<PixelRect>,
}

pub trait Desktop {
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    fn geometry(&self, window: u64) -> Result<WindowGeometry, CaptureError>;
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
