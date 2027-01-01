use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use animemoria_media::{PixelLayout, VideoFormat};
use screencapturekit::cm::{CMSampleBufferSCExt as _, CMTime, SCFrameStatus};
use screencapturekit::cv::CVPixelBuffer;
use screencapturekit::prelude::*;
use screencapturekit::stream::configuration::{color_matrix, color_space};

use super::session::{Command, Running, stream};
use super::{find, pixels, platform};
use crate::{
    CaptureError, CaptureEvent, CaptureSession, Content, EventSink, FramePlan, FramePlanner,
    VideoSource, counter_to_time, full_rect, resize_target,
};

pub struct MacVideo;

impl VideoSource for MacVideo {
    fn start(&self, window: u64, sink: EventSink) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let sink = sink.session();
        let target = find(window)?;
        let filter = SCContentFilter::create().with_window(&target).build();
        let frame = target.frame();
        let scale = f64::from(filter.point_pixel_scale());
        let size = full_rect(frame.size.width, frame.size.height, scale)
            .ok_or_else(|| platform("window has no area"))?;
        let (control, commands) = channel();
        let initial = configuration((size.width, size.height));
        let mut stream = stream(&filter, &initial, control.clone());
        let grabber = Grabber {
            sink: sink.clone(),
            control: control.clone(),
            state: Mutex::default(),
        };
        stream
            .add_output_handler(grabber, SCStreamOutputType::Screen)
            .ok_or_else(|| platform("video output was refused"))?;
        let running = Running {
            stream,
            configuration: initial,
            commands,
            control,
            sink,
        };
        running.start(Some(window), |stream, size| {
            let next = configuration(size);
            stream.update_configuration(&next).map_err(platform)?;
            Ok(next)
        })
    }
}

pub(crate) fn configuration((width, height): (u32, u32)) -> SCStreamConfiguration {
    SCStreamConfiguration::new()
        .with_width(width)
        .with_height(height)
        .with_pixel_format(PixelFormat::YCbCr_420v)
        .with_color_matrix(color_matrix::ITU_R_709_2)
        .with_color_space_name(color_space::SRGB)
        .with_minimum_frame_interval(&CMTime::new(1, 60))
        .with_shows_cursor(false)
        .with_includes_child_windows(false)
}

#[derive(Default)]
struct State {
    planner: FramePlanner,
    requested: Option<(u32, u32)>,
}

struct Grabber {
    sink: EventSink,
    control: Sender<Command>,
    state: Mutex<State>,
}

impl Grabber {
    fn forward(&self, sample: &CMSampleBuffer) -> Result<(), CaptureError> {
        if sample.frame_status() != Some(SCFrameStatus::Complete) {
            return Ok(());
        }
        let (buffer, surface) = image(sample)?;
        if !self.resizing(sample, surface) {
            self.deliver(sample, &buffer, surface)?;
        }
        Ok(())
    }

    fn deliver(
        &self,
        sample: &CMSampleBuffer,
        buffer: &CVPixelBuffer,
        surface: (u32, u32),
    ) -> Result<(), CaptureError> {
        if let Some(plan) = self.plan(sample, surface)? {
            self.emit(plan, pixels::read(buffer)?);
        }
        Ok(())
    }

    fn plan(
        &self,
        sample: &CMSampleBuffer,
        (width, height): (u32, u32),
    ) -> Result<Option<FramePlan>, CaptureError> {
        let at = time_of(sample.presentation_timestamp())?;
        let ticks = i64::try_from(at.as_nanos() / 100).map_err(platform)?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(state.planner.plan(ticks, width, height))
    }

    fn resizing(&self, sample: &CMSampleBuffer, surface: (u32, u32)) -> bool {
        let wanted = content(sample).and_then(|content| resize_target(surface, content));
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(size) = wanted
            && state.requested != wanted
        {
            self.control.send(Command::Resize(size)).ok();
        }
        state.requested = wanted;
        wanted.is_some()
    }

    fn emit(&self, plan: FramePlan, pixels: Vec<u8>) {
        let at = plan.at;
        if let Some((width, height)) = plan.resized {
            self.sink.send(CaptureEvent::Resized { at, width, height });
        }
        let format = VideoFormat {
            width: plan.width,
            height: plan.height,
            layout: PixelLayout::Nv12,
        };
        self.sink.send(CaptureEvent::Video { at, format, pixels });
    }
}

impl SCStreamOutputTrait for Grabber {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, _: SCStreamOutputType) {
        if let Err(error) = self.forward(&sample) {
            self.sink.send(CaptureEvent::Failed(error));
        }
    }
}

fn image(sample: &CMSampleBuffer) -> Result<(CVPixelBuffer, (u32, u32)), CaptureError> {
    let buffer = sample
        .pixel_buffer()
        .ok_or_else(|| platform("frame has no image"))?;
    let surface = pixels::size(&buffer)?;
    Ok((buffer, surface))
}

fn content(sample: &CMSampleBuffer) -> Option<Content> {
    let rect = sample.content_rect()?;
    Some(Content {
        width: rect.size.width,
        height: rect.size.height,
        content_scale: sample.content_scale()?,
        scale_factor: sample.scale_factor()?,
    })
}

pub fn time_of(stamp: CMTime) -> Result<Duration, CaptureError> {
    counter_to_time(stamp.value, i64::from(stamp.timescale))
        .ok_or_else(|| platform("invalid presentation timestamp"))
}
