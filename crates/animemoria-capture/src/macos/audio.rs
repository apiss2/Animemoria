use std::sync::mpsc::channel;

use screencapturekit::prelude::*;

use super::session::{Running, stream};
use super::video::time_of;
use super::{APPLICATION_AUDIO, platform, shareable};
use crate::{AudioSource, CaptureError, CaptureEvent, CaptureSession, EventSink, interleave};

pub struct MacAudio;

impl AudioSource for MacAudio {
    fn start(
        &self,
        process_id: u32,
        sink: EventSink,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let sink = sink.session();
        let filter = application(process_id)?;
        let (control, commands) = channel();
        let initial = configuration();
        let mut stream = stream(&filter, &initial, control.clone());
        stream
            .add_output_handler(Listener { sink: sink.clone() }, SCStreamOutputType::Audio)
            .ok_or_else(|| platform("audio output was refused"))?;
        let running = Running {
            stream,
            configuration: initial,
            commands,
            control,
            sink,
        };
        running.start(None, |_, _| Ok(configuration()))
    }
}

fn application(process_id: u32) -> Result<SCContentFilter, CaptureError> {
    let content = shareable()?;
    let display = content
        .displays()
        .into_iter()
        .next()
        .ok_or_else(|| platform("no display is available"))?;
    let application = content
        .applications()
        .into_iter()
        .find(|a| u32::try_from(a.process_id()) == Ok(process_id))
        .ok_or_else(|| platform("application cannot be captured"))?;
    Ok(SCContentFilter::create()
        .with_display(&display)
        .with_including_applications(&[&application], &[])
        .build())
}

fn configuration() -> SCStreamConfiguration {
    SCStreamConfiguration::new()
        .with_width(2)
        .with_height(2)
        .with_minimum_frame_interval(&CMTime::new(1, 1))
        .with_captures_audio(true)
        .with_sample_rate(APPLICATION_AUDIO.sample_rate as i32)
        .with_channel_count(i32::from(APPLICATION_AUDIO.channels))
}

struct Listener {
    sink: EventSink,
}

impl Listener {
    fn forward(&self, sample: &CMSampleBuffer) -> Result<(), CaptureError> {
        let list = sample
            .audio_buffer_list()
            .ok_or_else(|| platform("audio sample has no buffers"))?;
        let planes: Vec<(u32, &[u8])> = list
            .iter()
            .map(|buffer| (buffer.number_channels(), buffer.data()))
            .collect();
        let samples = interleave(&planes, APPLICATION_AUDIO.channels).map_err(platform)?;
        let at = time_of(sample.presentation_timestamp())?;
        self.sink.send(CaptureEvent::Audio { at, samples });
        Ok(())
    }
}

impl SCStreamOutputTrait for Listener {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, _: SCStreamOutputType) {
        if let Err(error) = self.forward(&sample) {
            self.sink.send(CaptureEvent::Failed(error));
        }
    }
}
