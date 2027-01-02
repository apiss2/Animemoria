mod holding;
mod permission;
mod playback;
mod quiet;
mod recording;
mod screenshot;
mod settings;
mod statistics;
mod tray;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use animemoria_capture::{
    AudioSource, CaptureError, CaptureEvent, CaptureSession, Desktop, EventSink, VideoSource,
    WindowGeometry, WindowInfo,
};
use animemoria_core::{Action, History, PixelRect, ReplayState, Settings};
use animemoria_daemon::{
    Clipboard, Event, Files, Flow, Input, Layout, MediaSession, MediaSessions, Notifier, Osd,
    Platform, Recent, Resident, Setup, Shell, Shortcuts, Tray, TrayItem, TrayMenu, Ui, run,
};
use animemoria_ipc::{Message, PlaybackReport, Screen, VideoBox};
use animemoria_media::{PixelLayout, VideoEncoder, VideoFormat};
use chrono::{Local, TimeDelta};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
const PATIENCE: Duration = Duration::from_secs(20);

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[derive(Default)]
struct World {
    now: Duration,
    windows: Vec<WindowInfo>,
    video: Vec<EventSink>,
    audio: Vec<EventSink>,
    still: Option<u8>,
    refuse_audio: bool,
    denied: bool,
    unlisted: bool,
    retries: u32,
    media: Vec<MediaSession>,
    days: i64,
}

#[derive(Default)]
struct Seen {
    notices: Vec<String>,
    offered: Vec<Option<i64>>,
    images: Vec<(u32, u32, u8)>,
    overlays: Vec<String>,
    statuses: Vec<String>,
    registrations: Vec<BTreeMap<Action, String>>,
    refuse_shortcuts: bool,
    opened: Vec<Screen>,
    refuse_screens: bool,
    menus: Vec<TrayMenu>,
    revealed: Vec<PathBuf>,
}

#[derive(Clone, Default)]
struct Fake {
    world: Arc<Mutex<World>>,
    seen: Arc<Mutex<Seen>>,
}

struct Running(EventSink);

impl CaptureSession for Running {
    fn stop(self: Box<Self>) -> Result<(), CaptureError> {
        self.0.stop();
        Ok(())
    }
}

impl Desktop for Fake {
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let world = self.world.lock().unwrap();
        if world.denied {
            return Err(CaptureError::PermissionDenied);
        }
        if world.unlisted {
            return Err(CaptureError::Platform("busy".into()));
        }
        Ok(world.windows.clone())
    }

    fn geometry(&self, _window: u64) -> Result<WindowGeometry, CaptureError> {
        let client = PixelRect {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        };
        Ok(WindowGeometry {
            client,
            viewport: None,
        })
    }

    fn now(&self) -> Result<Duration, CaptureError> {
        Ok(self.world.lock().unwrap().now)
    }

    fn retry_access(&self) {
        self.world.lock().unwrap().retries += 1;
    }
}

impl VideoSource for Fake {
    fn start(
        &self,
        _window: u64,
        sink: EventSink,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let mut world = self.world.lock().unwrap();
        if let Some(luma) = world.still {
            sink.send(video(world.now, luma));
        }
        world.video.push(sink.clone());
        Ok(Box::new(Running(sink)))
    }
}

impl AudioSource for Fake {
    fn start(
        &self,
        _process: u32,
        sink: EventSink,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let mut world = self.world.lock().unwrap();
        if world.refuse_audio {
            return Err(CaptureError::Platform("no sound device".into()));
        }
        world.audio.push(sink.clone());
        Ok(Box::new(Running(sink)))
    }
}

impl MediaSessions for Fake {
    fn sessions(&self) -> Vec<MediaSession> {
        self.world.lock().unwrap().media.clone()
    }
}

impl Notifier for Fake {
    fn notify(&self, title: &str, _body: &str, capture: Option<i64>) {
        let mut seen = self.seen.lock().unwrap();
        seen.notices.push(title.to_owned());
        seen.offered.push(capture);
    }
}

impl Clipboard for Fake {
    fn copy_image(&self, width: u32, height: u32, rgb: &[u8]) -> Result<(), String> {
        let image = (width, height, rgb[0]);
        self.seen.lock().unwrap().images.push(image);
        Ok(())
    }
}

impl Osd for Fake {
    fn show(&self, text: &str) {
        self.seen.lock().unwrap().overlays.push(text.to_owned());
    }

    fn busy(&self, text: &str) {
        let shown = format!("busy {text}");
        self.seen.lock().unwrap().overlays.push(shown);
    }

    fn hide(&self) {
        self.seen.lock().unwrap().overlays.push("hide".to_owned());
    }
}

impl Tray for Fake {
    fn show(&self, menu: &TrayMenu) {
        let mut seen = self.seen.lock().unwrap();
        seen.statuses.push(menu.status.clone());
        seen.menus.push(menu.clone());
    }
}

impl Files for Fake {
    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        self.seen.lock().unwrap().revealed.push(folder.to_owned());
        Ok(())
    }
}

impl Shortcuts for Fake {
    fn register(&self, shortcuts: &BTreeMap<Action, String>) -> Result<(), String> {
        let mut seen = self.seen.lock().unwrap();
        if seen.refuse_shortcuts {
            return Err("taken".into());
        }
        seen.registrations.push(shortcuts.clone());
        Ok(())
    }
}

impl Ui for Fake {
    fn open(&mut self, screen: &Screen) -> io::Result<()> {
        let mut seen = self.seen.lock().unwrap();
        if seen.refuse_screens {
            return Err(io::Error::other("cannot start"));
        }
        seen.opened.push(screen.clone());
        Ok(())
    }

    fn process_ids(&mut self) -> Vec<u32> {
        Vec::new()
    }
}

fn video(at: Duration, luma: u8) -> CaptureEvent {
    let mut pixels = vec![luma; (WIDTH * HEIGHT) as usize];
    pixels.resize((WIDTH * HEIGHT * 3 / 2) as usize, 128);
    CaptureEvent::Video {
        at,
        format: VideoFormat {
            width: WIDTH,
            height: HEIGHT,
            layout: PixelLayout::Nv12,
        },
        pixels,
    }
}

fn window(id: u64, title: &str, audible: bool, active: bool) -> WindowInfo {
    WindowInfo {
        id,
        title: title.into(),
        process_id: 1000 + id as u32,
        browser: true,
        active,
        audible,
    }
}

struct Rig {
    fake: Fake,
    resident: Resident,
    inbox: Receiver<Event>,
    layout: Layout,
    home: tempfile::TempDir,
}

impl Rig {
    fn new(windows: Vec<WindowInfo>) -> Self {
        Self::encoding_with(windows, "ffmpeg")
    }

    fn encoding_with(windows: Vec<WindowInfo>, ffmpeg: &str) -> Self {
        let fake = Fake::default();
        fake.world.lock().unwrap().windows = windows;
        let home = tempfile::tempdir().unwrap();
        let at = |name: &str| home.path().join(name);
        let layout = Layout::new(&at("config"), &at("data"), &at("pictures"));
        let (events, inbox) = channel();
        let resident = Resident::new(Setup {
            platform: Platform {
                desktop: Box::new(fake.clone()),
                video: Box::new(fake.clone()),
                audio: Box::new(fake.clone()),
                media: Box::new(fake.clone()),
            },
            shell: Shell {
                notifier: Arc::new(fake.clone()),
                clipboard: Arc::new(fake.clone()),
                osd: Box::new(fake.clone()),
                shortcuts: Box::new(fake.clone()),
                tray: Box::new(fake.clone()),
                files: Box::new(fake.clone()),
                ui: Box::new(fake.clone()),
            },
            layout: layout.clone(),
            ffmpeg: ffmpeg.into(),
            encoder: VideoEncoder::X264,
            clock: {
                let world = fake.world.clone();
                Box::new(move || Local::now() + TimeDelta::days(world.lock().unwrap().days))
            },
            events,
        })
        .unwrap();
        Self {
            fake,
            resident,
            inbox,
            layout,
            home,
        }
    }

    fn at(&mut self, time: u64) {
        self.fake.world.lock().unwrap().now = ms(time);
        self.resident.advance();
    }

    fn play(&mut self, times: impl IntoIterator<Item = u64>) {
        for time in times {
            let sink = self.fake.world.lock().unwrap().video.last().cloned();
            sink.unwrap()
                .send(video(ms(time), 40 + (time / 100 % 20) as u8 * 10));
            self.at(time);
        }
    }

    fn press(&mut self, action: Action) {
        let input = Input::Shortcut(action, Instant::now());
        self.resident.dispatch(Event::Input(input));
    }

    fn finish(&mut self) {
        let event = self.inbox.recv_timeout(PATIENCE).unwrap();
        self.resident.dispatch(event);
    }

    fn ask(&mut self, request: Message) -> Message {
        let (reply, answer) = channel();
        self.resident.dispatch(Event::Request(request, reply));
        answer.recv().unwrap()
    }

    fn saved(&self) -> Vec<PathBuf> {
        let history = History::open(&self.layout.history).unwrap();
        let captures = history.recent(10).unwrap();
        captures.into_iter().map(|c| c.saved_path).collect()
    }

    fn saved_all(&self) -> Vec<PathBuf> {
        let history = History::open(&self.layout.history).unwrap();
        let captures = history.recent(100).unwrap();
        captures.into_iter().map(|c| c.saved_path).collect()
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.fake.seen.lock().unwrap()
    }

    fn capturing(&self) -> bool {
        let world = self.fake.world.lock().unwrap();
        world.video.iter().any(|sink| !sink.stopped())
    }

    fn set_windows(&self, windows: Vec<WindowInfo>) {
        self.fake.world.lock().unwrap().windows = windows;
    }
}

fn anime(audible: bool) -> Vec<WindowInfo> {
    vec![window(1, "anime", audible, true)]
}

fn grey(path: &Path) -> (u32, u32, u8) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    (info.width, info.height, pixels[0])
}

fn shade(luma: u8) -> u8 {
    ((f64::from(luma) - 16.0) * 255.0 / 219.0).round() as u8
}

fn duration_of(path: &Path) -> f64 {
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

const TAB: &str = "作品の再生";

fn browser() -> Vec<WindowInfo> {
    vec![window(1, "作品の再生 - Google Chrome", false, true)]
}

fn watching(playing: bool) -> PlaybackReport {
    PlaybackReport {
        window_title: TAB.into(),
        playing,
        position_seconds: Some(30.0),
        video: Some(VideoBox {
            left: 0.0,
            top: 20.0,
            width: 320.0,
            height: 160.0,
            inner_width: 320.0,
            inner_height: 180.0,
            device_pixel_ratio: 1.0,
            video_width: 320,
            video_height: 160,
        }),
        service: Some("danime".into()),
        work_title: Some("作品: 第2期".into()),
        episode: Some("#3".into()),
        confidence: Some(0.95),
    }
}

impl Rig {
    fn hear(&mut self, report: PlaybackReport) {
        assert_eq!(self.ask(Message::Playback(report)), Message::Accepted);
    }

    fn choose(&mut self, item: TrayItem) {
        self.resident.dispatch(Event::Input(Input::Tray(item)));
    }
}
