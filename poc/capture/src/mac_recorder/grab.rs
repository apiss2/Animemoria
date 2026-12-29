use std::sync::mpsc::SyncSender;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use animemoria_media::{PixelLayout, VideoFormat};
use anyhow::{Context as _, Result, ensure};
use screencapturekit::cm::{CMSampleBufferSCExt as _, CMTime, SCFrameStatus};
use screencapturekit::prelude::*;

use super::{AUDIO, audio, pixels};

pub enum Packet {
    Video {
        time: Duration,
        size: VideoFormat,
        pixels: Vec<u8>,
    },
    Audio {
        time: Duration,
        samples: Vec<u8>,
    },
}

#[derive(Default)]
pub struct Stats {
    pub readbacks: Vec<Duration>,
    pub skipped: u32,
    pub audio_buffers: usize,
    pub peak: f32,
    pub failure: Option<anyhow::Error>,
}

struct State {
    packets: Option<SyncSender<Packet>>,
    stats: Stats,
}

pub struct Grabber(Mutex<State>);

impl Grabber {
    pub fn new(packets: SyncSender<Packet>) -> Self {
        Self(Mutex::new(State {
            packets: Some(packets),
            stats: Stats::default(),
        }))
    }

    pub fn finish(&self) -> Stats {
        let mut state = self.state();
        state.packets = None;
        std::mem::take(&mut state.stats)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn video(&self, sample: &CMSampleBuffer) -> Result<()> {
        if sample.frame_status() != Some(SCFrameStatus::Complete) {
            self.state().stats.skipped += 1;
            return Ok(());
        }
        let began = Instant::now();
        let buffer = sample.pixel_buffer().context("frame has no image")?;
        let image = pixels::read(&buffer)?;
        let readback = began.elapsed();
        let time = time_of(sample.presentation_timestamp())?;
        let packets = {
            let mut state = self.state();
            state.stats.readbacks.push(readback);
            state.packets.clone()
        };
        if let Some(packets) = packets {
            packets
                .send(Packet::Video {
                    time,
                    size: VideoFormat {
                        width: image.width,
                        height: image.height,
                        layout: PixelLayout::Nv12,
                    },
                    pixels: image.nv12,
                })
                .context("encoder stopped accepting frames")?;
        }
        Ok(())
    }

    fn audio(&self, sample: &CMSampleBuffer) -> Result<()> {
        let list = sample
            .audio_buffer_list()
            .context("audio sample has no buffers")?;
        let planes: Vec<(u32, &[u8])> = list
            .iter()
            .map(|buffer| (buffer.number_channels(), buffer.data()))
            .collect();
        let samples = audio::interleave(&planes, AUDIO.channels)?;
        let time = time_of(sample.presentation_timestamp())?;
        let packets = {
            let mut state = self.state();
            state.stats.audio_buffers = planes.len();
            for chunk in samples.as_chunks::<4>().0 {
                state.stats.peak = state.stats.peak.max(f32::from_le_bytes(*chunk).abs());
            }
            state.packets.clone()
        };
        if let Some(packets) = packets {
            packets
                .send(Packet::Audio { time, samples })
                .context("encoder stopped accepting audio")?;
        }
        Ok(())
    }

    pub fn accept(&self, sample: &CMSampleBuffer, of_type: SCStreamOutputType) {
        let outcome = match of_type {
            SCStreamOutputType::Screen => self.video(sample),
            SCStreamOutputType::Audio => self.audio(sample),
            _ => Ok(()),
        };
        if let Err(error) = outcome {
            let mut state = self.state();
            state.packets = None;
            state.stats.failure.get_or_insert(error);
        }
    }
}

fn time_of(stamp: CMTime) -> Result<Duration> {
    ensure!(
        stamp.value >= 0 && stamp.timescale > 0,
        "invalid presentation timestamp"
    );
    let nanos = i128::from(stamp.value) * 1_000_000_000 / i128::from(stamp.timescale);
    Ok(Duration::from_nanos(u64::try_from(nanos)?))
}
