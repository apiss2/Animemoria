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
    Clip, EncodeSettings, Recorder, VideoEncoder, VideoFormat, detect_encoder, export,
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
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            let Ok(event) = self.events.recv_timeout(left) else {
                break;
            };
            match event {
                CaptureEvent::Video { at, format, pixels } => {
                    seen.frames += 1;
                    if seen.frames == 30 {
                        seen.sample = Some((format, pixels.clone()));
                    }
                    recorder.push_video(at, format, pixels).unwrap();
                }
                CaptureEvent::Audio { at, samples } => {
                    seen.peak = samples
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .fold(seen.peak, |p, s| p.max(f32::from_le_bytes(*s).abs()));
                    recorder.push_audio(at, &samples).unwrap();
                }
                CaptureEvent::Resized { width, height, .. } => seen.sizes.push((width, height)),
                CaptureEvent::Closed => seen.closed = true,
                CaptureEvent::Failed(error) => panic!("{error}"),
            }
        }
    }

    fn finish(self, recorder: &mut Recorder) {
        for session in self.sessions {
            session.stop().unwrap();
        }
        recorder.seal().unwrap();
    }
}

#[derive(Default)]
struct Seen {
    frames: u32,
    sample: Option<(VideoFormat, Vec<u8>)>,
    peak: f32,
    sizes: Vec<(u32, u32)>,
    closed: bool,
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

fn save(recorder: &mut Recorder, encoder: VideoEncoder, output: &Path) -> Vec<Clip> {
    let clips = recorder.tail(Duration::from_secs(60)).unwrap();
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

fn hardware() -> VideoEncoder {
    detect_encoder(Path::new("ffmpeg"), VideoEncoder::WINDOWS).unwrap()
}

fn bar_source() -> String {
    let colors = [
        "0xffffff", "0xffff00", "0x00ffff", "0x00ff00", "0xff00ff", "0xff0000", "0x0000ff",
        "0x808080",
    ];
    let inputs: String = colors
        .iter()
        .enumerate()
        .map(|(i, c)| format!("color=c={c}:s=160x720:r=30,format=rgb24[c{i}];"))
        .collect();
    let labels: String = (0..colors.len()).map(|i| format!("[c{i}]")).collect();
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
    live.finish(&mut recorder);
    let output = output_folder().join(format!("{name}.mp4"));
    save(&mut recorder, encoder, &output);

    let (format, captured) = seen.sample.unwrap();
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "2", "-i"])
        .arg(&output)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv",
        ])
        .args(["-pix_fmt", "bgra", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    let row = (client.y + client.height / 2) as usize;
    let mut worst = 0;
    for bar in 0..8 {
        let column = (client.x + client.width * (2 * bar + 1) / 16) as usize;
        let at = (row * format.width as usize + column) * 4;
        let even = (row * (format.width as usize & !1) + column) * 4;
        let (source, saved) = (&captured[at..at + 3], &decoded[even..even + 3]);
        println!("bar {bar}: captured {source:?} saved {saved:?}");
        for (a, b) in source.iter().zip(saved) {
            worst = worst.max(a.abs_diff(*b));
        }
    }
    println!(
        "{name}: encoder {} frames {} size {}x{} worst channel difference {worst}",
        encoder.name(),
        seen.frames,
        format.width,
        format.height
    );
    assert!(worst <= 4);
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
    live.finish(&mut recorder);
    let output = output_folder().join("resize.mp4");
    let clips = save(&mut recorder, encoder, &output);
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
    live.record(&mut recorder, Duration::from_secs(75), &mut seen);
    live.finish(&mut recorder);
    save(&mut recorder, encoder, &folder.join("sync.mp4"));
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

fn magenta_corners(bgra: &[u8], width: usize) -> [u32; 4] {
    let mut corners = [u32::MAX, u32::MAX, 0, 0];
    for (index, pixel) in bgra.as_chunks::<4>().0.iter().enumerate() {
        if pixel[0] > 240 && pixel[1] < 20 && pixel[2] > 240 {
            let (x, y) = ((index % width) as u32, (index / width) as u32);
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
    let found = magenta_corners(&pixels, format.width as usize);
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
