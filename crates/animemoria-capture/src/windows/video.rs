use std::time::Duration;

use animemoria_media::{PixelLayout, VideoFormat};
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

use super::platform;
use crate::{
    CaptureError, CaptureEvent, CaptureSession, EventSink, FrameLimiter, SizeTracker, VideoSource,
};

const DELIVERY_INTERVAL: Duration = Duration::from_millis(1);

pub struct WindowsVideo;

impl VideoSource for WindowsVideo {
    fn start(&self, window: u64, sink: EventSink) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let sink = sink.session();
        let settings = Settings::new(
            find(window)?,
            CursorCaptureSettings::WithoutCursor,
            DrawBorderSettings::WithoutBorder,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Custom(DELIVERY_INTERVAL),
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            sink.clone(),
        );
        let control = Grabber::start_free_threaded(settings).map_err(platform)?;
        Ok(Box::new(VideoSession {
            sink,
            control: Some(control),
        }))
    }
}

fn find(window: u64) -> Result<Window, CaptureError> {
    Window::enumerate()
        .map_err(platform)?
        .into_iter()
        .find(|candidate| candidate.as_raw_hwnd() as u64 == window)
        .ok_or(CaptureError::WindowNotFound)
}

struct VideoSession {
    sink: EventSink,
    control: Option<CaptureControl<Grabber, CaptureError>>,
}

impl VideoSession {
    fn halt(&mut self) -> Result<(), CaptureError> {
        self.sink.stop();
        self.control
            .take()
            .map_or(Ok(()), |control| control.stop().map_err(platform))
    }
}

impl CaptureSession for VideoSession {
    fn stop(mut self: Box<Self>) -> Result<(), CaptureError> {
        self.halt()
    }
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        self.halt().ok();
    }
}

struct Grabber {
    sink: EventSink,
    size: SizeTracker,
    limiter: FrameLimiter,
    scratch: Vec<u8>,
}

impl Grabber {
    fn forward(&mut self, frame: &mut Frame) -> Result<bool, CaptureError> {
        let ticks = frame.timestamp().map_err(platform)?.Duration;
        let at = Duration::from_nanos(u64::try_from(ticks).map_err(platform)? * 100);
        if !self.limiter.admits(at) {
            return Ok(true);
        }
        let format = VideoFormat {
            width: frame.width(),
            height: frame.height(),
            layout: PixelLayout::Bgra,
        };
        let buffer = frame.buffer().map_err(platform)?;
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch).to_vec();
        let VideoFormat { width, height, .. } = format;
        let resized = self.size.changed(width, height);
        if resized && !self.sink.send(CaptureEvent::Resized { at, width, height }) {
            return Ok(false);
        }
        Ok(self.sink.send(CaptureEvent::Video { at, format, pixels }))
    }
}

impl GraphicsCaptureApiHandler for Grabber {
    type Flags = EventSink;
    type Error = CaptureError;

    fn new(context: Context<Self::Flags>) -> Result<Self, CaptureError> {
        Ok(Self {
            sink: context.flags,
            size: SizeTracker::default(),
            limiter: FrameLimiter::default(),
            scratch: Vec::new(),
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), CaptureError> {
        let delivered = self.forward(frame).unwrap_or_else(|error| {
            self.sink.send(CaptureEvent::Failed(error));
            false
        });
        if !delivered {
            control.stop();
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), CaptureError> {
        self.sink.send(CaptureEvent::Closed);
        Ok(())
    }
}
