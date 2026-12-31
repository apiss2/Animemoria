#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use animemoria_capture::{
    APPLICATION_AUDIO, AudioSource, CaptureError, CaptureEvent, CaptureSession, Desktop, EventSink,
    VideoSource, WindowInfo, WindowsAudio, WindowsDesktop, WindowsVideo,
};
use animemoria_media::{
    Clip, EncodeSettings, RawFrame, RawFrameRing, Recorder, VideoEncoder, detect_encoder, export,
};
use winsafe as w;

fn output_folder() -> PathBuf {
    let folder = std::env::var_os("ANIMEMORIA_DEVICE_OUT").expect("set ANIMEMORIA_DEVICE_OUT");
    PathBuf::from(folder)
}

struct Player(Child);

impl Player {
    fn start(title: &str, source: &[&str]) -> Self {
        let child = Command::new("ffplay")
            .args([
                "-v",
                "error",
                "-window_title",
                title,
                "-x",
                "1280",
                "-y",
                "720",
            ])
            .args(source)
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn window(desktop: &WindowsDesktop, title: &str) -> WindowInfo {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let found = desktop.windows().unwrap();
        if let Some(window) = found.into_iter().find(|w| w.title == title) {
            thread::sleep(Duration::from_secs(1));
            return window;
        }
        assert!(Instant::now() < deadline, "window {title} did not appear");
        thread::sleep(Duration::from_millis(100));
    }
}

const WAIT: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(100);

struct Live {
    events: Receiver<CaptureEvent>,
    sessions: Vec<Box<dyn CaptureSession>>,
}

impl Live {
    fn start(window: &WindowInfo) -> Self {
        let (sink, events) = EventSink::channel(64);
        let sessions = vec![
            WindowsVideo.start(window.id, sink.clone()).unwrap(),
            WindowsAudio.start(window.process_id, sink).unwrap(),
        ];
        Self { events, sessions }
    }

    fn record(&self, recorder: &mut Recorder, length: Duration, seen: &mut Seen) {
        let until = Instant::now() + length;
        let mut ticked = Instant::now();
        while Instant::now() < until {
            if ticked.elapsed() >= TICK {
                ticked = Instant::now();
                recorder.tick(WindowsDesktop.now().unwrap()).unwrap();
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
    discard: bool,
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
                if !self.discard {
                    recorder.push_video(at, format, pixels).unwrap();
                }
            }
            CaptureEvent::Audio { at, samples } => {
                self.peak = samples
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .fold(self.peak, |p, s| p.max(f32::from_le_bytes(*s).abs()));
                if !self.discard {
                    recorder.push_audio(at, &samples).unwrap();
                }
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

fn save(recorder: &Recorder, encoder: VideoEncoder, output: &Path) -> Vec<Clip> {
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let started = Instant::now();
    export(&settings(encoder), &clips, None, output).unwrap();
    println!(
        "saved {} segments, {} bytes in {:?}",
        clips.len(),
        recorder.buffered_bytes(),
        started.elapsed()
    );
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
    live.record(recorder, Duration::from_secs(3), seen);
    let (clips, waited) = waiting.join().unwrap();
    export(&settings(encoder), &clips, None, output).unwrap();
    println!("saved while recording after waiting {waited:?}");
    assert_eq!(clips.len(), 1);
    assert!(waited < Duration::from_secs(2));
}

fn hardware() -> VideoEncoder {
    detect_encoder(Path::new("ffmpeg"), VideoEncoder::WINDOWS).unwrap()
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

fn bar_source() -> String {
    let inputs: String = BARS
        .iter()
        .enumerate()
        .map(|(i, [r, g, b])| {
            format!("color=c=0x{r:02x}{g:02x}{b:02x}:s=160x720:r=30,format=rgb24[c{i}];")
        })
        .collect();
    let labels: String = (0..BARS.len()).map(|i| format!("[c{i}]")).collect();
    format!("{inputs}{labels}hstack=inputs=8,format=bgra")
}

fn colors_match(encoder: VideoEncoder, name: &str) {
    let desktop = WindowsDesktop::new().unwrap();
    let title = format!("animemoria-{name}");
    let graph = bar_source();
    let _player = Player::start(&title, &["-f", "lavfi", "-i", &graph]);
    let window = window(&desktop, &title);
    let client = desktop.geometry(window.id).unwrap().client;
    let live = Live::start(&window);
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, Duration::from_secs(4), &mut seen);
    live.stop(&mut recorder);
    let output = output_folder().join(format!("{name}.mp4"));
    save(&recorder, encoder, &output);

    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "2", "-i"])
        .arg(&output)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv",
        ])
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    let row = (client.y + client.height / 2) as usize;
    let mut worst = 0;
    for (bar, source) in BARS.iter().enumerate() {
        let column = client.x as usize + client.width as usize * (2 * bar + 1) / 16;
        let at = (row * seen.size.0 as usize + column) * 3;
        let saved = &decoded[at..at + 3];
        println!("bar {bar}: source {source:?} saved {saved:?}");
        for (a, b) in source.iter().zip(saved) {
            worst = worst.max(a.abs_diff(*b));
        }
    }
    println!(
        "{name}: encoder {} frames {} size {:?} worst channel difference {worst}",
        encoder.name(),
        seen.frames,
        seen.size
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
    let unavailable_first = [VideoEncoder::Amf, VideoEncoder::X264];
    let chosen = detect_encoder(Path::new("ffmpeg"), &unavailable_first).unwrap();
    assert_eq!(chosen, VideoEncoder::X264);
    colors_match(chosen, "colors-x264");
}

#[test]
#[ignore = "needs a desktop session"]
fn keeps_recording_while_the_window_is_resized_and_closed() {
    let desktop = WindowsDesktop::new().unwrap();
    let title = "animemoria-resize";
    let player = Player::start(title, &["-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30"]);
    let window = window(&desktop, title);
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    let second = Duration::from_secs(1);
    live.record(&mut recorder, second * 3, &mut seen);
    for (width, height) in [(1000, 700), (900, 500)] {
        w::EnumWindows(|candidate| {
            if candidate.ptr() as u64 == window.id {
                candidate
                    .SetWindowPos(
                        w::HwndPlace::None,
                        w::POINT { x: 0, y: 0 },
                        w::SIZE {
                            cx: width,
                            cy: height,
                        },
                        w::co::SWP::NOMOVE | w::co::SWP::NOZORDER,
                    )
                    .unwrap();
            }
            true
        })
        .unwrap();
        live.record(&mut recorder, second * 3, &mut seen);
    }
    drop(player);
    live.record(&mut recorder, second, &mut seen);
    live.stop(&mut recorder);
    let output = output_folder().join("resize.mp4");
    let clips = save(&recorder, encoder, &output);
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
    let desktop = WindowsDesktop::new().unwrap();
    let folder = output_folder();
    let source = folder.join("flash.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=1280x720:r=60:d=100",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:sample_rate=48000:d=100",
        ])
        .args(["-vf", "drawbox=c=white:t=fill:enable='lt(mod(t,2),0.1)'"])
        .args(["-af", "volume=0:enable='gte(mod(t,2),0.1)'"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    let title = "animemoria-sync";
    let _player = Player::start(title, &[source.to_str().unwrap()]);
    let window = window(&desktop, title);
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    live.record(&mut recorder, Duration::from_secs(72), &mut seen);
    let live_output = folder.join("live.mp4");
    save_while_recording(&live, &mut recorder, &mut seen, encoder, &live_output);
    live.stop(&mut recorder);
    save(&recorder, encoder, &folder.join("sync.mp4"));
    println!("frames {} audio peak {}", seen.frames, seen.peak);
    assert!(seen.peak > 0.01);
}

#[test]
#[ignore = "needs a desktop session"]
fn reports_missing_windows() {
    let desktop = WindowsDesktop::new().unwrap();
    assert_eq!(desktop.geometry(0), Err(CaptureError::WindowNotFound));
    let (sink, _events) = EventSink::channel(1);
    let started = WindowsVideo.start(0, sink);
    assert_eq!(started.err(), Some(CaptureError::WindowNotFound));
}

struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        Command::new("taskkill")
            .args(["/T", "/F", "/PID", &self.0.id().to_string()])
            .output()
            .ok();
        self.0.wait().ok();
    }
}

fn magenta_corners(nv12: &[u8], width: usize, height: usize) -> [u32; 4] {
    let mut corners = [u32::MAX, u32::MAX, 0, 0];
    for (index, luma) in nv12[..width * height].iter().enumerate() {
        let (x, y) = (index % width, index / width);
        let chroma = width * height + y / 2 * width + (x & !1);
        if luma.abs_diff(78) < 8 && nv12[chroma] > 200 && nv12[chroma + 1] > 210 {
            let (x, y) = (x as u32, y as u32);
            corners = [
                corners[0].min(x),
                corners[1].min(y),
                corners[2].max(x + 1),
                corners[3].max(y + 1),
            ];
        }
    }
    corners
}

#[test]
#[ignore = "needs a desktop session and ANIMEMORIA_BROWSER"]
fn finds_the_browser_viewport() {
    let desktop = WindowsDesktop::new().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let page = folder.path().join("page.html");
    std::fs::write(
        &page,
        "<title>animemoria-viewport</title><body style='background:#ff00ff'>",
    )
    .unwrap();
    let url = page.to_str().unwrap().replace('\\', "/");
    let profile = folder.path().join("profile");
    let _browser = Browser(
        Command::new(std::env::var_os("ANIMEMORIA_BROWSER").unwrap())
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check"])
            .args(["--window-size=900,600", &format!("--app=file:///{url}")])
            .spawn()
            .unwrap(),
    );
    let window = window(&desktop, "animemoria-viewport");
    let viewport = desktop.geometry(window.id).unwrap().viewport.unwrap();
    let (sink, events) = EventSink::channel(4);
    let session = WindowsVideo.start(window.id, sink).unwrap();
    let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
    session.stop().unwrap();
    let CaptureEvent::Video { format, pixels, .. } = event else {
        panic!("{event:?}");
    };
    let found = magenta_corners(&pixels, format.width as usize, format.height as usize);
    let expected = [
        viewport.x,
        viewport.y,
        viewport.x + viewport.width,
        viewport.y + viewport.height,
    ];
    println!("viewport {expected:?} drawn {found:?}");
    for (a, b) in expected.into_iter().zip(found) {
        assert!(a.abs_diff(b) <= 2);
    }
}

fn cpu_seconds() -> (f64, f64) {
    let script = format!(
        "(Get-Process -Id {0}).CPU; (Get-CimInstance Win32_Process -Filter 'ParentProcessId={0} and Name=\"ffmpeg.exe\"' | ForEach-Object {{ (Get-Process -Id $_.ProcessId).CPU }} | Measure-Object -Sum).Sum",
        std::process::id()
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    let mut values = text
        .split_whitespace()
        .map(|v| v.parse::<f64>().unwrap_or(0.0));
    (values.next().unwrap_or(0.0), values.next().unwrap_or(0.0))
}

#[test]
#[ignore = "needs a desktop session"]
fn costs_of_a_1080p60_recording() {
    let desktop = WindowsDesktop::new().unwrap();
    let title = "animemoria-cost";
    let _player = Player::start(
        title,
        &[
            "-noborder",
            "-left",
            "0",
            "-top",
            "0",
            "-x",
            "1920",
            "-y",
            "1080",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1920x1080:r=60",
        ],
    );
    let window = window(&desktop, title);
    let capture_only = std::env::var_os("ANIMEMORIA_CAPTURE_ONLY").is_some();
    let live = Live::start(&window);
    let encoder = hardware();
    let (mut recorder, mut seen) = (recorder(encoder), Seen::default());
    seen.discard = capture_only;
    live.record(&mut recorder, Duration::from_secs(10), &mut seen);
    let (before, frames, started) = (cpu_seconds(), seen.frames, Instant::now());
    live.record(&mut recorder, Duration::from_secs(40), &mut seen);
    let (after, elapsed) = (cpu_seconds(), started.elapsed().as_secs_f64());
    let processors = thread::available_parallelism().unwrap().get() as f64;
    let percent = |a: f64, b: f64| (a - b).max(0.0) / elapsed / processors * 100.0;
    let own = percent(after.0, before.0);
    let child = percent(after.1, before.1);
    println!(
        "size {:?} fps {:.1} capture {own:.2}% ffmpeg {child:.2}% total {:.2}% of {processors} processors",
        seen.size,
        f64::from(seen.frames - frames) / elapsed,
        own + child
    );
    println!(
        "raw ring {} frames {} bytes",
        seen.raw.len(),
        seen.raw.byte_len()
    );
    assert!(seen.raw.byte_len() <= 200_000_000);
    if !capture_only {
        let output = output_folder().join("cost.mp4");
        save_while_recording(&live, &mut recorder, &mut seen, encoder, &output);
        assert!(own + child <= 3.0);
    }
    live.stop(&mut recorder);
}

#[test]
#[ignore = "needs a desktop session"]
fn tells_which_window_is_playing_sound() {
    let desktop = WindowsDesktop::new().unwrap();
    let audible = |source: &str, title: &str| {
        let _player = Player::start(title, &["-f", "lavfi", "-i", source]);
        window(&desktop, title);
        thread::sleep(Duration::from_secs(1));
        window(&desktop, title).audible
    };
    assert!(audible(
        "testsrc2=s=320x180[out0];sine=frequency=440[out1]",
        "animemoria-loud"
    ));
    assert!(!audible("testsrc2=s=320x180", "animemoria-mute"));
}
