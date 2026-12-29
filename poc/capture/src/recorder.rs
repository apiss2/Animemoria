use std::collections::VecDeque;
use std::env;
use std::io::{self, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use animemoria_media::{
    AudioFormat, FragmentRing, MatroskaWriter, PixelLayout, Track, VideoFormat,
};
use anyhow::{Context as _, Result, anyhow, bail};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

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
    border: DrawBorderSettings,
}

enum Packet {
    Video {
        ticks: i64,
        size: VideoFormat,
        pixels: Vec<u8>,
    },
    Audio {
        ticks: i64,
        samples: Vec<u8>,
    },
}

struct Grabber {
    packets: SyncSender<Packet>,
    scratch: Vec<u8>,
}

impl GraphicsCaptureApiHandler for Grabber {
    type Flags = SyncSender<Packet>;
    type Error = anyhow::Error;

    fn new(context: Context<Self::Flags>) -> Result<Self> {
        Ok(Self {
            packets: context.flags,
            scratch: Vec::new(),
        })
    }

    fn on_frame_arrived(&mut self, frame: &mut Frame, _: InternalCaptureControl) -> Result<()> {
        let ticks = frame.timestamp()?.Duration;
        let size = VideoFormat {
            width: frame.width(),
            height: frame.height(),
            layout: PixelLayout::Bgra,
        };
        let buffer = frame.buffer()?;
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch).to_vec();
        self.packets
            .send(Packet::Video {
                ticks,
                size,
                pixels,
            })
            .context("encoder stopped accepting frames")
    }
}

fn capture_audio(pid: u32, stop: &AtomicBool, packets: &SyncSender<Packet>) -> Result<f32> {
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};

    windows_core::init_mta()?;
    let format = WaveFormat::new(
        32,
        32,
        SampleType::Float,
        AUDIO.sample_rate as usize,
        AUDIO.channels.into(),
        None,
    );
    let mut client = AudioClient::new_application_loopback_client(pid, true).join()?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut bytes = VecDeque::new();
    let mut peak = 0.0_f32;
    client.start_stream()?;
    while !stop.load(Ordering::Relaxed) {
        if event.wait_for_event(100).is_err() {
            continue;
        }
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            let info = capture.read_from_device_to_deque(&mut bytes)?;
            let samples: Vec<u8> = bytes.drain(..).collect();
            for chunk in samples.as_chunks::<4>().0 {
                peak = peak.max(f32::from_le_bytes(*chunk).abs());
            }
            let ticks = info.timestamp as i64;
            packets
                .send(Packet::Audio { ticks, samples })
                .context("encoder stopped accepting audio")?;
        }
    }
    client.stop_stream()?;
    Ok(peak)
}

fn spawn_encoder(ffmpeg: &str) -> Result<Child> {
    let child = Command::new(ffmpeg)
        .args(["-v", "error", "-f", "matroska", "-i", "pipe:0"])
        .args(["-map", "0:v", "-map", "0:a"])
        .args(["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2"])
        .args(["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"])
        .args(["-c:v", "h264_nvenc", "-b:v", "16M", "-bf", "0"])
        .args(["-force_key_frames", "expr:gte(t,n_forced*1)"])
        .args(["-forced-idr", "1", "-g", "600"])
        .args(["-af", "aresample=async=1", "-c:a", "aac", "-b:a", "192k"])
        .args(["-movflags", "frag_keyframe+empty_moov+default_base_moof"])
        .args(["-f", "mp4", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    Ok(child)
}

fn feed_encoder(input: ChildStdin, packets: Receiver<Packet>) -> Result<u32> {
    let mut writer = None;
    let mut input = Some(input);
    let mut frames = 0;
    for packet in packets {
        match packet {
            Packet::Video {
                ticks,
                size,
                pixels,
            } => {
                if let Some(input) = input.take() {
                    let muxer = MatroskaWriter::new(input, size, AUDIO)?;
                    writer = Some((muxer, size, ticks));
                }
                let (muxer, expected, origin) = writer.as_mut().context("muxer missing")?;
                if size != *expected {
                    bail!("window was resized during the recording");
                }
                muxer.write(Track::Video, since(*origin, ticks), &pixels)?;
                frames += 1;
            }
            Packet::Audio { ticks, samples } => {
                if let Some((muxer, _, origin)) = writer.as_mut()
                    && ticks >= *origin
                {
                    muxer.write(Track::Audio, since(*origin, ticks), &samples)?;
                }
            }
        }
    }
    Ok(frames)
}

fn since(origin: i64, ticks: i64) -> Duration {
    Duration::from_nanos(u64::try_from(ticks - origin).unwrap_or(0) * 100)
}

fn fill_ring(mut encoded: impl Read, retain: Duration) -> Result<FragmentRing> {
    let mut ring = FragmentRing::new(retain, usize::MAX);
    let mut chunk = vec![0; 1 << 16];
    loop {
        let length = encoded.read(&mut chunk)?;
        if length == 0 {
            return Ok(ring);
        }
        ring.push(&chunk[..length])?;
    }
}

fn save(ring: &FragmentRing, ffmpeg: &str, output: &str) -> Result<()> {
    let mut remuxer = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-i", "pipe:0", "-c", "copy"])
        .args(["-movflags", "+faststart", output])
        .stdin(Stdio::piped())
        .spawn()?;
    let input = remuxer.stdin.take().context("remuxer stdin missing")?;
    let mut input = Some(input);
    ring.write_range(Duration::ZERO, Duration::MAX, |_| {
        input
            .take()
            .map(BufWriter::new)
            .ok_or_else(|| std::io::Error::other("ring holds several segments"))
    })?;
    let status = remuxer.wait()?;
    if !status.success() {
        bail!("remux failed: {status}");
    }
    Ok(())
}

fn joined<T>(handle: JoinHandle<Result<T>>) -> Result<T> {
    handle.join().map_err(|_| anyhow!("thread panicked"))?
}

fn options() -> Result<Options> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [title, retain, ffmpeg, output, border] = arguments.as_slice() else {
        bail!("usage: <window title> <retain seconds> <ffmpeg> <output.mp4> <border|noborder>");
    };
    Ok(Options {
        title: title.clone(),
        retain: Duration::from_secs(retain.parse()?),
        ffmpeg: ffmpeg.clone(),
        output: output.clone(),
        border: match border.as_str() {
            "border" => DrawBorderSettings::WithBorder,
            "noborder" => DrawBorderSettings::WithoutBorder,
            other => bail!("unknown border setting: {other}"),
        },
    })
}

pub fn run() -> Result<()> {
    let options = options()?;
    let window = Window::from_contains_name(&options.title)?;
    let pid = window.process_id()?;
    let mut encoder = spawn_encoder(&options.ffmpeg)?;
    let input = encoder.stdin.take().context("encoder stdin missing")?;
    let encoded = encoder.stdout.take().context("encoder stdout missing")?;
    println!("audio pid={pid} encoder pid={}", encoder.id());

    let (packets, queue) = mpsc::sync_channel(QUEUE_PACKETS);
    let retain = options.retain;
    let ring = thread::spawn(move || fill_ring(encoded, retain));
    let feeder = thread::spawn(move || feed_encoder(input, queue));
    let stop = Arc::new(AtomicBool::new(false));
    let audio = {
        let (stop, packets) = (stop.clone(), packets.clone());
        thread::spawn(move || capture_audio(pid, &stop, &packets))
    };
    let settings = Settings::new(
        window,
        CursorCaptureSettings::WithoutCursor,
        options.border,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        packets,
    );
    let video = Grabber::start_free_threaded(settings)
        .map_err(|error| anyhow!("capture failed: {error}"))?;

    println!("recording; press Enter to save");
    io::stdout().flush()?;
    io::stdin().read_line(&mut String::new())?;

    stop.store(true, Ordering::Relaxed);
    video
        .stop()
        .map_err(|error| anyhow!("capture failed: {error}"))?;
    let peak = joined(audio)?;
    let frames = joined(feeder)?;
    let ring = joined(ring)?;
    let status = encoder.wait()?;
    if !status.success() {
        bail!("encoder failed: {status}");
    }
    println!(
        "frames={frames} audio peak={peak:.4} ring fragments={} bytes={}",
        ring.len(),
        ring.byte_len()
    );
    save(&ring, &options.ffmpeg, &options.output)?;
    println!("saved {}", options.output);
    Ok(())
}
