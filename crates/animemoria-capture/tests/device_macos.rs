#![cfg(target_os = "macos")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use animemoria_capture::{
    APPLICATION_AUDIO, AudioSource, CaptureError, CaptureEvent, CaptureSession, Desktop, EventSink,
    MacAudio, MacDesktop, MacVideo, VideoSource, WindowInfo,
};
use animemoria_media::{
    Clip, EncodeSettings, RawFrame, RawFrameRing, Recorder, VideoEncoder, detect_encoder, export,
};

const WAIT: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(100);
const SECOND: Duration = Duration::from_secs(1);

fn output_folder() -> PathBuf {
    let folder = std::env::var_os("ANIMEMORIA_DEVICE_OUT").expect("set ANIMEMORIA_DEVICE_OUT");
    PathBuf::from(folder)
}

struct Player(Child);

impl Player {
    fn ffplay(title: &str, source: &[&str]) -> Self {
        let child = Command::new("ffplay")
            .args(["-v", "error", "-window_title", title])
            .args(["-x", "960", "-y", "540"])
            .args(source)
            .spawn()
            .unwrap();
        Self(child)
    }

    fn bars(title: &str) -> Self {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/window.swift");
        let child = Command::new("swift")
            .args([script, title])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        Self(child)
    }

    fn tell(&mut self, command: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{command}").unwrap();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn window(desktop: &MacDesktop, title: &str) -> WindowInfo {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let found = desktop.windows().unwrap();
        if found.iter().any(|w| w.title == title) {
            thread::sleep(SECOND);
            let found = desktop.windows().unwrap();
            return found.into_iter().find(|w| w.title == title).unwrap();
        }
        assert!(Instant::now() < deadline, "window {title} did not appear");
        thread::sleep(TICK);
    }
}

struct Live {
    events: Receiver<CaptureEvent>,
    sessions: Vec<Box<dyn CaptureSession>>,
}

impl Live {
    fn start(window: &WindowInfo) -> Self {
        let (sink, events) = EventSink::channel(64);
        let sessions = vec![
            MacVideo.start(window.id, sink.clone()).unwrap(),
            MacAudio.start(window.process_id, sink).unwrap(),
        ];
        Self { events, sessions }
    }

    fn record(&self, recorder: &mut Recorder, length: Duration, seen: &mut Seen) {
        let until = Instant::now() + length;
        let mut ticked = Instant::now();
        let clock = MacDesktop::new().unwrap();
        while Instant::now() < until {
            if ticked.elapsed() >= TICK {
                ticked = Instant::now();
                recorder.tick(clock.now().unwrap()).unwrap();
            }
            if let Ok(event) = self.events.recv_timeout(TICK) {
                seen.take(recorder, event);
            }
        }
    }

    fn stop(self, recorder: &mut Recorder) {
        for session in self.sessions {
            session.stop().unwrap();
        }
        recorder.seal().unwrap();
    }
}

#[derive(Default)]
struct Seen {
    frames: u32,
    raw: RawFrameRing,
    peak: f32,
    sizes: Vec<(u32, u32)>,
    size: (u32, u32),
    closed: bool,
}

impl Seen {
    fn take(&mut self, recorder: &mut Recorder, event: CaptureEvent) {
        match event {
            CaptureEvent::Video { at, format, pixels } => {
                self.frames += 1;
                self.size = (format.width, format.height);
                self.raw.push(RawFrame {
                    at,
                    width: format.width,
                    height: format.height,
                    layout: format.layout,
                    pixels: pixels.as_slice().into(),
                });
                recorder.push_video(at, format, pixels).unwrap();
            }
            CaptureEvent::Audio { at, samples } => {
                self.peak = samples
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .fold(self.peak, |p, s| p.max(f32::from_le_bytes(*s).abs()));
                recorder.push_audio(at, &samples).unwrap();
            }
            CaptureEvent::Resized { width, height, .. } => self.sizes.push((width, height)),
            CaptureEvent::Closed => self.closed = true,
            CaptureEvent::Failed(error) => panic!("{error}"),
        }
    }
}

fn settings(encoder: VideoEncoder) -> EncodeSettings {
    EncodeSettings {
        ffmpeg: "ffmpeg".into(),
        encoder,
        bitrate_mbps: 16,
        audio: APPLICATION_AUDIO,
    }
}

fn recorder(encoder: VideoEncoder) -> Recorder {
    Recorder::new(settings(encoder), Duration::from_secs(60), 512 << 20)
}

fn hardware() -> VideoEncoder {
    detect_encoder(Path::new("ffmpeg"), VideoEncoder::MACOS).unwrap()
}

fn save(recorder: &Recorder, encoder: VideoEncoder, output: &Path) -> Vec<Clip> {
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    export(&settings(encoder), &clips, None, output).unwrap();
    println!("saved {} segments to {}", clips.len(), output.display());
    clips
}

fn save_while_recording(
    live: &Live,
    recorder: &mut Recorder,
    seen: &mut Seen,
    encoder: VideoEncoder,
    output: &Path,
) {
    let requested = recorder.tail(Duration::from_secs(60));
    let started = Instant::now();
    let waiting = thread::spawn(move || (requested.wait(WAIT).unwrap(), started.elapsed()));
    live.record(recorder, SECOND * 3, seen);
    let (clips, waited) = waiting.join().unwrap();
    export(&settings(encoder), &clips, None, output).unwrap();
    println!("saved while recording after waiting {waited:?}");
    assert_eq!(clips.len(), 1);
    assert!(waited < SECOND * 2);
}

const BARS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [128, 128, 128],
];

fn colors_match(encoder: VideoEncoder, name: &str) {
    let desktop = MacDesktop::new().unwrap();
    let title = format!("animemoria-{name}");
    let _player = Player::bars(&title);
    let window = window(&desktop, &title);
    let client = desktop.geometry(window.id).unwrap().client;
    let live = Live::start(&window);
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, SECOND * 3, &mut seen);
    live.stop(&mut recorder);
    let output = output_folder().join(format!("{name}.mp4"));
    save(&recorder, encoder, &output);

    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "1", "-i"])
        .arg(&output)
        .args(["-frames:v", "1"])
        .args([
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv:flags=accurate_rnd+full_chroma_int",
        ])
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    let row = (client.height / 2) as usize;
    let mut worst = 0;
    for (bar, source) in BARS.iter().enumerate() {
        let column = client.width as usize * (2 * bar + 1) / 16;
        let at = (row * seen.size.0 as usize + column) * 3;
        let saved = &decoded[at..at + 3];
        println!("bar {bar}: source {source:?} saved {saved:?}");
        for (a, b) in source.iter().zip(saved) {
            worst = worst.max(a.abs_diff(*b));
        }
    }
    println!(
        "{name}: encoder {} size {:?} client {client:?} active {} worst difference {worst}",
        encoder.name(),
        seen.size,
        window.active
    );
    assert!(worst <= 2);
}

#[test]
#[ignore = "needs a desktop session"]
fn hardware_encoder_keeps_colors() {
    colors_match(hardware(), "colors-hardware");
}

#[test]
#[ignore = "needs a desktop session"]
fn software_fallback_keeps_colors() {
    let unavailable_first = [VideoEncoder::Nvenc, VideoEncoder::X264];
    let chosen = detect_encoder(Path::new("ffmpeg"), &unavailable_first).unwrap();
    assert_eq!(chosen, VideoEncoder::X264);
    colors_match(chosen, "colors-x264");
}

#[test]
#[ignore = "needs a desktop session"]
fn keeps_recording_while_the_window_is_resized_and_closed() {
    let desktop = MacDesktop::new().unwrap();
    let title = "animemoria-resize";
    let mut player = Player::bars(title);
    let window = window(&desktop, title);
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, SECOND * 3, &mut seen);
    for command in ["resize 500 350", "resize 800 450"] {
        player.tell(command);
        live.record(&mut recorder, SECOND * 3, &mut seen);
    }
    player.tell("close");
    live.record(&mut recorder, SECOND * 3, &mut seen);
    live.stop(&mut recorder);
    let clips = save(&recorder, encoder, &output_folder().join("resize.mp4"));
    for clip in &clips {
        println!("segment {:?}", clip.info);
    }
    println!("resize events {:?} closed {}", seen.sizes, seen.closed);
    assert_eq!(seen.sizes.len(), 2);
    assert_eq!(clips.len(), 3);
    assert!(seen.closed);
}

#[test]
#[ignore = "needs a desktop session"]
fn records_sixty_seconds_of_flashes_and_beeps() {
    let desktop = MacDesktop::new().unwrap();
    let folder = output_folder();
    let source = folder.join("flash.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "color=black:s=960x540:r=60:d=100", "-f", "lavfi"])
        .args(["-i", "sine=frequency=1000:sample_rate=48000:d=100"])
        .args(["-vf", "drawbox=c=white:t=fill:enable='lt(mod(t,2),0.1)'"])
        .args(["-af", "volume=0:enable='gte(mod(t,2),0.1)'"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    let title = "animemoria-sync";
    let _player = Player::ffplay(title, &[source.to_str().unwrap()]);
    let window = window(&desktop, title);
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, SECOND * 62, &mut seen);
    let live_output = folder.join("live.mp4");
    save_while_recording(&live, &mut recorder, &mut seen, encoder, &live_output);
    live.stop(&mut recorder);
    let clips = save(&recorder, encoder, &folder.join("sync.mp4"));
    println!("frames {} audio peak {}", seen.frames, seen.peak);
    assert_eq!(clips.len(), 1);
    assert!(seen.peak > 0.01);
}

#[test]
#[ignore = "needs a desktop session"]
fn reports_missing_windows() {
    let desktop = MacDesktop::new().unwrap();
    assert_eq!(desktop.geometry(0), Err(CaptureError::WindowNotFound));
    let (sink, _events) = EventSink::channel(1);
    let started = MacVideo.start(0, sink);
    assert_eq!(started.err(), Some(CaptureError::WindowNotFound));
}

fn cpu_seconds(pattern: &str) -> f64 {
    let listed = Command::new("ps")
        .args(["-axo", "pid=,ppid=,time=,comm="])
        .output()
        .unwrap();
    let own = std::process::id().to_string();
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let wanted = match pattern {
                "self" => fields[0] == own,
                "ffmpeg" => fields[1] == own && fields[3].ends_with("ffmpeg"),
                name => fields[3].ends_with(name),
            };
            wanted.then(|| {
                fields[2].split(':').fold(0.0, |total, part| {
                    total * 60.0 + part.parse::<f64>().unwrap()
                })
            })
        })
        .sum()
}

const MEASURED: [&str; 4] = ["self", "ffmpeg", "replayd", "VTEncoderXPCService"];

fn shares(live: &Live, recorder: &mut Recorder, seen: &mut Seen) -> [f64; 4] {
    let before = MEASURED.map(cpu_seconds);
    let (frames, started) = (seen.frames, Instant::now());
    live.record(recorder, SECOND * 30, seen);
    let after = MEASURED.map(cpu_seconds);
    let elapsed = started.elapsed().as_secs_f64();
    let processors = thread::available_parallelism().unwrap().get() as f64;
    println!(
        "size {:?} fps {:.1}",
        seen.size,
        f64::from(seen.frames - frames) / elapsed
    );
    std::array::from_fn(|i| (after[i] - before[i]) / elapsed / processors * 100.0)
}

#[test]
#[ignore = "needs a desktop session"]
fn costs_of_a_1080p60_recording() {
    let desktop = MacDesktop::new().unwrap();
    let title = "animemoria-cost";
    let pattern = "testsrc2=s=1920x1080:r=60[out0];sine=frequency=440[out1]";
    let _player = Player::ffplay(title, &["-noborder", "-f", "lavfi", "-i", pattern]);
    let window = window(&desktop, title);
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, SECOND * 8, &mut seen);
    let cost = shares(&live, &mut recorder, &mut seen);
    println!("percent of all processors {MEASURED:?} = {cost:.2?}");
    println!(
        "raw ring {} frames {} bytes",
        seen.raw.len(),
        seen.raw.byte_len()
    );
    let output = output_folder().join("cost.mp4");
    save_while_recording(&live, &mut recorder, &mut seen, encoder, &output);
    live.stop(&mut recorder);

    let (sink, events) = EventSink::channel(64);
    let video_only = Live {
        events,
        sessions: vec![MacVideo.start(window.id, sink).unwrap()],
    };
    let (mut recorder, mut seen) = (self::recorder(encoder), Seen::default());
    video_only.record(&mut recorder, SECOND * 8, &mut seen);
    let without_audio = shares(&video_only, &mut recorder, &mut seen);
    println!("without the audio stream {MEASURED:?} = {without_audio:.2?}");
    video_only.stop(&mut recorder);
    assert!(seen.raw.byte_len() <= 200_000_000);
    assert!(cost[0] + cost[1] <= 3.0);
}

#[test]
#[ignore = "needs a desktop session"]
fn a_window_on_another_space_stays_listed_and_a_hidden_one_does_not() {
    let desktop = MacDesktop::new().unwrap();
    let mut watched = Player::bars("animemoria-watched");
    let found = window(&desktop, "animemoria-watched");
    assert!(!found.browser);
    let mut cover = Player::bars("animemoria-cover");
    window(&desktop, "animemoria-cover");
    let listed = || {
        desktop
            .windows()
            .unwrap()
            .into_iter()
            .find(|w| w.id == found.id)
    };

    cover.tell("fullscreen");
    thread::sleep(SECOND * 4);
    assert!(!listed().expect("a window on another Space").active);
    desktop.geometry(found.id).unwrap();
    let (sink, events) = EventSink::channel(8);
    let video = MacVideo.start(found.id, sink).unwrap();
    assert!(matches!(
        events.recv_timeout(WAIT),
        Ok(CaptureEvent::Video { .. })
    ));
    video.stop().unwrap();
    drop(cover);

    watched.tell("hide");
    thread::sleep(SECOND * 3);
    assert!(listed().is_none());
    let (sink, _events) = EventSink::channel(8);
    let audio = MacAudio.start(found.process_id, sink).unwrap();
    audio.stop().unwrap();
}
