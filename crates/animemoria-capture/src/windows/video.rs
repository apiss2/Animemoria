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

use super::convert::Nv12Converter;
use super::platform;
use crate::{
    CaptureError, CaptureEvent, CaptureSession, EventSink, FramePlan, FramePlanner, VideoSource,
};

pub struct WindowsVideo;

impl VideoSource for WindowsVideo {
    fn start(&self, window: u64, sink: EventSink) -> Result<Box<dyn CaptureSession>, CaptureError> {
        const DELIVERY_INTERVAL: Duration = Duration::from_millis(1);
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
    planner: FramePlanner,
    converter: Option<Nv12Converter>,
}

impl Grabber {
    fn forward(&mut self, frame: &mut Frame) -> Result<bool, CaptureError> {
        let ticks = frame.timestamp().map_err(platform)?.Duration;
        let Some(plan) = self.planner.plan(ticks, frame.width(), frame.height()) else {
            return Ok(true);
        };
        let pixels = self.convert(frame, (plan.width, plan.height))?;
        Ok(self.emit(plan, pixels))
    }

    fn convert(&mut self, frame: &Frame, size: (u32, u32)) -> Result<Vec<u8>, CaptureError> {
        let current = self.converter.take().filter(|c| c.size() == size);
        let converter = match current {
            Some(converter) => converter,
            None => Nv12Converter::new(frame.device(), frame.device_context(), size)?,
        };
        let pixels = converter.convert(frame.as_raw_texture())?;
        self.converter = Some(converter);
        Ok(pixels)
    }

    fn emit(&self, plan: FramePlan, pixels: Vec<u8>) -> bool {
        let at = plan.at;
        if let Some((width, height)) = plan.resized
            && !self.sink.send(CaptureEvent::Resized { at, width, height })
        {
            return false;
        }
        let format = VideoFormat {
            width: plan.width,
            height: plan.height,
            layout: PixelLayout::Nv12,
        };
        self.sink.send(CaptureEvent::Video { at, format, pixels })
    }
}

impl GraphicsCaptureApiHandler for Grabber {
    type Flags = EventSink;
    type Error = CaptureError;

    fn new(context: Context<Self::Flags>) -> Result<Self, CaptureError> {
        Ok(Self {
            sink: context.flags,
            planner: FramePlanner::default(),
            converter: None,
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
