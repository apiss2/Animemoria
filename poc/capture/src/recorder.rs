use std::collections::VecDeque;
use std::env;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

#[derive(Clone)]
struct Options {
    title: String,
    duration: Duration,
    ffmpeg: String,
    output: String,
    audio_pid: u32,
}

struct Recorder {
    options: Options,
    started: Instant,
    encoder: Option<(Child, u32, u32)>,
    scratch: Vec<u8>,
    frames: u32,
    busy: Duration,
}

impl Recorder {
    fn spawn_encoder(&self, width: u32, height: u32) -> Result<Child> {
        let size = format!("{width}x{height}");
        let child = Command::new(&self.options.ffmpeg)
            .args(["-v", "error", "-y", "-use_wallclock_as_timestamps", "1"])
            .args(["-f", "rawvideo", "-pix_fmt", "bgra", "-s", &size, "-i", "-"])
            .args(["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2"])
            .args(["-fps_mode", "passthrough", "-c:v", "h264_nvenc"])
            .args(["-b:v", "16M", "-g", "60", &self.options.output])
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(child)
    }

    fn finish(&mut self) -> Result<()> {
        let (mut child, width, height) = self.encoder.take().context("no frame arrived")?;
        drop(child.stdin.take());
        let status = child.wait()?;
        let mean = self.busy.as_secs_f64() * 1000.0 / f64::from(self.frames);
        println!(
            "video: {width}x{height} frames={} readback+pipe={mean:.2}ms encoder={status}",
            self.frames
        );
        Ok(())
    }
}

impl GraphicsCaptureApiHandler for Recorder {
    type Flags = Options;
    type Error = anyhow::Error;

    fn new(context: Context<Self::Flags>) -> Result<Self> {
        Ok(Self {
            options: context.flags,
            started: Instant::now(),
            encoder: None,
            scratch: Vec::new(),
            frames: 0,
            busy: Duration::ZERO,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<()> {
        let began = Instant::now();
        let (width, height) = (frame.width(), frame.height());
        if self.encoder.is_none() {
            let child = self.spawn_encoder(width, height)?;
            self.encoder = Some((child, width, height));
        }
        let (child, expected_width, expected_height) =
            self.encoder.as_mut().context("encoder missing")?;
        if (width, height) != (*expected_width, *expected_height) {
            bail!("window was resized during the measurement");
        }
        let buffer = frame.buffer()?;
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch);
        child
            .stdin
            .as_mut()
            .context("encoder stdin closed")?
            .write_all(pixels)?;
        self.frames += 1;
        self.busy += began.elapsed();
        if self.started.elapsed() >= self.options.duration {
            self.finish()?;
            control.stop();
        }
        Ok(())
    }
}

fn record_audio(pid: u32, duration: Duration) -> Result<()> {
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};

    windows_core::init_mta()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    let mut client = AudioClient::new_application_loopback_client(pid, true).join()?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut bytes = VecDeque::new();
    let started = Instant::now();
    client.start_stream()?;
    while started.elapsed() < duration {
        if event.wait_for_event(500).is_err() {
            continue;
        }
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            capture.read_from_device_to_deque(&mut bytes)?;
        }
    }
    client.stop_stream()?;
    let samples: Vec<f32> = bytes
        .make_contiguous()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect();
    let peak = samples.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
    println!(
        "audio: seconds={:.2} peak={peak:.4}",
        samples.len() as f64 / 96_000.0
    );
    Ok(())
}

fn options() -> Result<Options> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [title, seconds, ffmpeg, output, audio_pid] = arguments.as_slice() else {
        bail!("usage: <window title> <seconds> <ffmpeg> <output.mp4> <audio pid>");
    };
    Ok(Options {
        title: title.clone(),
        duration: Duration::from_secs(seconds.parse()?),
        ffmpeg: ffmpeg.clone(),
        output: output.clone(),
        audio_pid: audio_pid.parse()?,
    })
}

pub fn run() -> Result<()> {
    let options = options()?;
    let (pid, duration) = (options.audio_pid, options.duration);
    let audio = thread::spawn(move || record_audio(pid, duration));
    let window = Window::from_contains_name(&options.title)?;
    let settings = Settings::new(
        window,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        options,
    );
    if let Err(error) = Recorder::start(settings) {
        bail!("capture failed: {error}");
    }
    audio.join().map_err(|_| anyhow!("audio thread panicked"))?
}
