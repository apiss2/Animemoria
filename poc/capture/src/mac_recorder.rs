use std::env;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use objc2_core_graphics::CGMainDisplayID;
use screencapturekit::cm::CMSampleBufferSCExt as _;
use screencapturekit::cm::SCFrameStatus;
use screencapturekit::prelude::*;
use screencapturekit::recording_output::{
    RecordingCallbacks, SCRecordingOutput, SCRecordingOutputCodec, SCRecordingOutputConfiguration,
    SCRecordingOutputFileType,
};

const SAMPLE_RATE: i32 = 48_000;
const CHANNELS: i32 = 2;
const FINISH_TIMEOUT: Duration = Duration::from_secs(10);

struct Options {
    title: String,
    duration: Duration,
    output: PathBuf,
}

#[derive(Default)]
struct AudioStats {
    values: usize,
    peak: f32,
}

#[derive(Clone, Default)]
struct Meter {
    frames: Arc<AtomicU32>,
    audio: Arc<Mutex<AudioStats>>,
}

impl Meter {
    fn count_frame(&self, sample: &CMSampleBuffer) {
        if sample.frame_status() == Some(SCFrameStatus::Complete) {
            self.frames.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn measure_audio(&self, sample: &CMSampleBuffer) {
        let Some(list) = sample.audio_buffer_list() else {
            return;
        };
        let mut stats = self.audio.lock().unwrap_or_else(PoisonError::into_inner);
        for buffer in &list {
            for chunk in buffer.data().as_chunks::<4>().0 {
                stats.values += 1;
                stats.peak = stats.peak.max(f32::from_le_bytes(*chunk).abs());
            }
        }
    }
}

impl SCStreamOutputTrait for Meter {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, of_type: SCStreamOutputType) {
        match of_type {
            SCStreamOutputType::Screen => self.count_frame(&sample),
            SCStreamOutputType::Audio => self.measure_audio(&sample),
            _ => {}
        }
    }
}

fn options() -> Result<Options> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [title, seconds, output] = arguments.as_slice() else {
        bail!("usage: <window title> <seconds> <output.mp4>");
    };
    Ok(Options {
        title: title.clone(),
        duration: Duration::from_secs(seconds.parse()?),
        output: PathBuf::from(output),
    })
}

fn find_window(title: &str) -> Result<SCWindow> {
    SCShareableContent::get()?
        .windows()
        .into_iter()
        .find(|window| window.title().is_some_and(|found| found.contains(title)))
        .with_context(|| format!("no window title contains {title:?}"))
}

fn pixels(points: f64, scale: f32) -> u32 {
    let whole = (points * f64::from(scale)) as u32;
    whole - whole % 2
}

fn recording(output: &Path, finished: Sender<Result<(), String>>) -> Result<SCRecordingOutput> {
    let configuration = SCRecordingOutputConfiguration::new()
        .with_output_url(output)
        .with_video_codec(SCRecordingOutputCodec::H264)
        .with_output_file_type(SCRecordingOutputFileType::MP4);
    let failed = finished.clone();
    let callbacks = RecordingCallbacks::new()
        .on_finish(move || {
            let _ = finished.send(Ok(()));
        })
        .on_fail(move |error| {
            let _ = failed.send(Err(error));
        });
    SCRecordingOutput::new_with_delegate(&configuration, callbacks)
        .context("recording output could not be created")
}

pub fn run() -> Result<()> {
    let options = options()?;
    CGMainDisplayID();
    let window = find_window(&options.title)?;
    let filter = SCContentFilter::create().with_window(&window).build();
    let frame = window.frame();
    let scale = filter.point_pixel_scale();
    let (width, height) = (
        pixels(frame.size.width, scale),
        pixels(frame.size.height, scale),
    );
    let configuration = SCStreamConfiguration::new()
        .with_width(width)
        .with_height(height)
        .with_shows_cursor(false)
        .with_captures_audio(true)
        .with_sample_rate(SAMPLE_RATE)
        .with_channel_count(CHANNELS);

    let meter = Meter::default();
    let mut stream = SCStream::new(&filter, &configuration);
    for kind in [SCStreamOutputType::Screen, SCStreamOutputType::Audio] {
        stream
            .add_output_handler(meter.clone(), kind)
            .context("output handler could not be added")?;
    }
    let (finished, outcome) = mpsc::channel();
    let recording = recording(&options.output, finished)?;
    stream.add_recording_output(&recording)?;
    stream.start_capture()?;
    thread::sleep(options.duration);
    stream.stop_capture()?;
    outcome
        .recv_timeout(FINISH_TIMEOUT)
        .context("recording did not finish")?
        .map_err(|error| anyhow!("recording failed: {error}"))?;

    let audio = meter.audio.lock().unwrap_or_else(PoisonError::into_inner);
    println!(
        "video: {width}x{height} frames={}",
        meter.frames.load(Ordering::Relaxed)
    );
    println!(
        "audio: seconds={:.2} peak={:.4}",
        audio.values as f64 / f64::from(SAMPLE_RATE * CHANNELS),
        audio.peak
    );
    Ok(())
}
