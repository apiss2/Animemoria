mod audio;
mod encode;
mod grab;
mod pixels;

use std::env;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use animemoria_media::AudioFormat;
use anyhow::{Context as _, Result, anyhow, bail, ensure};
use objc2_core_graphics::CGMainDisplayID;
use screencapturekit::cm::CMTime;
use screencapturekit::prelude::*;
use screencapturekit::stream::configuration::color_matrix;

use grab::Grabber;

const AUDIO: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 2,
};
const QUEUE_PACKETS: usize = 64;

struct Options {
    title: String,
    retain: Duration,
    ffmpeg: String,
    output: String,
    max_fps: i32,
    count_duplicates: bool,
}

struct Handler(Arc<Grabber>);

impl SCStreamOutputTrait for Handler {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, of_type: SCStreamOutputType) {
        self.0.accept(&sample, of_type);
    }
}

fn options() -> Result<Options> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [title, retain, ffmpeg, output, max_fps, duplicates] = arguments.as_slice() else {
        bail!(
            "usage: <window title> <retain seconds> <ffmpeg> <output.mp4> <max fps> <count|skip>"
        );
    };
    let max_fps = max_fps.parse()?;
    ensure!(max_fps > 0, "max fps must be positive");
    Ok(Options {
        title: title.clone(),
        retain: Duration::from_secs(retain.parse()?),
        ffmpeg: ffmpeg.clone(),
        output: output.clone(),
        max_fps,
        count_duplicates: match duplicates.as_str() {
            "count" => true,
            "skip" => false,
            other => bail!("unknown duplicate setting: {other}"),
        },
    })
}

fn find_window(title: &str) -> Result<SCWindow> {
    SCShareableContent::get()?
        .windows()
        .into_iter()
        .find(|window| window.title().is_some_and(|found| found.contains(title)))
        .with_context(|| format!("no window title contains {title:?}"))
}

fn pixel_length(points: f64, scale: f32) -> u32 {
    let whole = (points * f64::from(scale)) as u32;
    whole - whole % 2
}

fn start_stream(options: &Options, grabber: &Arc<Grabber>) -> Result<SCStream> {
    let window = find_window(&options.title)?;
    let filter = SCContentFilter::create().with_window(&window).build();
    let frame = window.frame();
    let scale = filter.point_pixel_scale();
    let configuration = SCStreamConfiguration::new()
        .with_width(pixel_length(frame.size.width, scale))
        .with_height(pixel_length(frame.size.height, scale))
        .with_pixel_format(PixelFormat::YCbCr_420v)
        .with_color_matrix(color_matrix::ITU_R_709_2)
        .with_minimum_frame_interval(&CMTime::new(1, options.max_fps))
        .with_shows_cursor(false)
        .with_captures_audio(true)
        .with_sample_rate(i32::try_from(AUDIO.sample_rate)?)
        .with_channel_count(i32::from(AUDIO.channels));
    let mut stream = SCStream::new(&filter, &configuration);
    for kind in [SCStreamOutputType::Screen, SCStreamOutputType::Audio] {
        stream
            .add_output_handler(Handler(grabber.clone()), kind)
            .context("output handler could not be added")?;
    }
    stream.start_capture()?;
    Ok(stream)
}

fn joined<T>(handle: JoinHandle<Result<T>>) -> Result<T> {
    handle.join().map_err(|_| anyhow!("thread panicked"))?
}

fn summary(samples: &mut [Duration]) -> String {
    if samples.is_empty() {
        return "none".to_owned();
    }
    samples.sort_unstable();
    let total: Duration = samples.iter().sum();
    format!(
        "mean={:.2}ms p95={:.2}ms",
        total.as_secs_f64() * 1000.0 / samples.len() as f64,
        samples[samples.len() * 95 / 100].as_secs_f64() * 1000.0
    )
}

pub fn run() -> Result<()> {
    let options = options()?;
    CGMainDisplayID();
    let mut encoder = encode::spawn_encoder(&options.ffmpeg)?;
    let input = encoder.stdin.take().context("encoder stdin missing")?;
    let encoded = encoder.stdout.take().context("encoder stdout missing")?;
    println!("encoder pid={}", encoder.id());

    let (packets, queue) = mpsc::sync_channel(QUEUE_PACKETS);
    let (retain, count) = (options.retain, options.count_duplicates);
    let ring = thread::spawn(move || encode::fill_ring(encoded, retain));
    let feeder = thread::spawn(move || encode::feed_encoder(input, queue, count));
    let grabber = Arc::new(Grabber::new(packets));
    let stream = start_stream(&options, &grabber)?;

    println!("recording; press Enter to save");
    io::stdout().flush()?;
    io::stdin().read_line(&mut String::new())?;

    stream.stop_capture()?;
    let mut stats = grabber.finish();
    let fed = feeder.join().map_err(|_| anyhow!("thread panicked"))?;
    let mut fed = fed?;
    if let Some(failure) = stats.failure.take() {
        return Err(failure);
    }
    let ring = joined(ring)?;
    let status = encoder.wait()?;
    if !status.success() {
        bail!("encoder failed: {status}");
    }
    println!(
        "frames={} duplicates={} skipped={}",
        fed.writes.len(),
        if count {
            fed.duplicates.to_string()
        } else {
            "not counted".to_owned()
        },
        stats.skipped
    );
    println!("readback {}", summary(&mut stats.readbacks));
    println!("pipe {}", summary(&mut fed.writes));
    println!(
        "audio buffers={} peak={:.4}",
        stats.audio_buffers, stats.peak
    );
    println!("ring fragments={} bytes={}", ring.len(), ring.byte_len());
    encode::save(&ring, &options.ffmpeg, &options.output)?;
    println!("saved {}", options.output);
    Ok(())
}
