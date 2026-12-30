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
use chrono::Local;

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
    media: Vec<MediaSession>,
}

#[derive(Default)]
struct Seen {
    notices: Vec<String>,
    images: Vec<(u32, u32, u8)>,
    overlays: Vec<String>,
    statuses: Vec<String>,
    registrations: Vec<BTreeMap<Action, String>>,
    refuse_shortcuts: bool,
    opened: Vec<Screen>,
    menus: Vec<TrayMenu>,
    revealed: Vec<PathBuf>,
    chosen: Option<PathBuf>,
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
        Ok(self.world.lock().unwrap().windows.clone())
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
    fn notify(&self, title: &str, _body: &str) {
        self.seen.lock().unwrap().notices.push(title.to_owned());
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
}

impl Tray for Fake {
    fn show(&self, menu: &TrayMenu) {
        let mut seen = self.seen.lock().unwrap();
        seen.statuses.push(menu.status.clone());
        seen.menus.push(menu.clone());
    }
}

impl Files for Fake {
    fn choose(&self, chosen: Box<dyn FnOnce(PathBuf) + Send>) {
        let path = self.seen.lock().unwrap().chosen.take();
        if let Some(path) = path {
            chosen(path);
        }
    }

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
        self.seen.lock().unwrap().opened.push(screen.clone());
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
            clock: Box::new(Local::now),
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

#[test]
fn a_screenshot_takes_the_picture_shown_before_the_delay() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play([100, 200, 300, 400, 500, 600]);
    rig.press(Action::Screenshot);
    rig.finish();
    let path = rig.saved().remove(0);
    let picture = (WIDTH, HEIGHT, shade(80));
    assert_eq!(grey(&path), picture);
    assert_eq!(rig.seen().images, [picture]);
    assert_eq!(rig.seen().notices, ["スクリーンショットを保存しました"]);
    assert!(path.starts_with(rig.layout.pictures.join("Animemoria")));
    let manifest = rig.layout.cache.join("1").join("candidates.json");
    assert!(!manifest.exists());
    rig.play([700, 800, 900, 1000]);
    rig.finish();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let frames = manifest["frames"].as_array().unwrap();
    let selected = manifest["selected"].as_u64().unwrap() as usize;
    assert_eq!(frames[selected]["offset_micros"], 0);
    assert!(frames.len() >= 8, "{}", frames.len());
}

#[test]
fn a_screenshot_of_a_silent_window_captures_one_picture_on_demand() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    assert!(!rig.capturing());
    rig.press(Action::Screenshot);
    rig.finish();
    assert!(!rig.capturing());
    assert_eq!(grey(&rig.saved()[0]), (WIDTH, HEIGHT, 128));
    rig.at(1000);
    rig.finish();
    assert!(rig.layout.cache.join("1").join("0.nv12").exists());
}

#[test]
fn immediate_editing_opens_the_screen_for_the_new_capture() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    let settings = Settings {
        edit_mode: animemoria_core::EditMode::Immediately,
        copy_to_clipboard: false,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
    rig.press(Action::Screenshot);
    rig.finish();
    assert!(rig.seen().opened.is_empty());
    rig.at(1000);
    rig.finish();
    assert_eq!(rig.seen().opened, [Screen::Capture(1)]);
    assert!(rig.seen().images.is_empty());
}

#[test]
fn failures_to_take_or_store_a_screenshot_are_reported() {
    let mut rig = Rig::new(Vec::new());
    rig.press(Action::Screenshot);
    assert_eq!(rig.seen().notices, ["撮影できません"]);

    rig.set_windows(anime(false));
    rig.press(Action::Screenshot);
    assert_eq!(rig.seen().notices.len(), 2);

    rig.fake.world.lock().unwrap().still = Some(126);
    std::fs::create_dir_all(rig.layout.pictures.parent().unwrap()).unwrap();
    std::fs::write(&rig.layout.pictures, b"not a folder").unwrap();
    rig.press(Action::Screenshot);
    rig.finish();
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "スクリーンショットを保存できません"
    );
    assert!(rig.saved().is_empty());
}

#[test]
fn saves_a_replay_while_it_keeps_recording_and_after_a_pause() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
    rig.play((1..=20).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.play((21..=30).map(|step| step * 100));
    rig.finish();
    let first = rig.saved().remove(0);
    assert!(first.metadata().unwrap().len() > 1000);
    assert_eq!(rig.seen().notices.last().unwrap(), "リプレイを保存しました");

    rig.set_windows(anime(false));
    rig.at(4100);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Holding {
            window: 1,
            since: ms(4100)
        }
    );
    assert!(rig.capturing());
    rig.press(Action::SaveReplay);
    rig.finish();
    assert_eq!(rig.saved().len(), 2);
    assert_eq!(rig.seen().statuses.last().unwrap(), "リプレイ保持中");

    rig.at(4100 + 5 * 60 * 1000);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().statuses.last().unwrap(), "待機中");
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

#[test]
fn records_from_the_first_press_to_the_second_even_without_sound() {
    let mut rig = Rig::new(anime(false));
    rig.at(0);
    assert!(!rig.capturing());
    rig.press(Action::ToggleRecording);
    assert!(rig.capturing());
    assert_eq!(rig.seen().overlays, ["録画開始"]);
    rig.play((1..=30).map(|step| step * 100));
    let state = rig.ask(Message::GetState);
    let Message::State(state) = state else {
        panic!("{state:?}");
    };
    assert_eq!(state.recording_seconds, Some(2));
    assert_eq!(rig.seen().statuses.last().unwrap(), "録画中 0:02");
    rig.press(Action::ToggleRecording);
    assert_eq!(rig.seen().overlays.last().unwrap(), "録画停止");
    rig.play([3100, 3200, 3300, 3400, 3500, 3600, 3700, 3800]);
    rig.finish();
    assert_eq!(rig.seen().notices, ["録画を保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((2.4..=3.6).contains(&length), "{length}");
}

#[test]
fn the_start_of_a_recording_can_reach_back_into_what_is_held() {
    let mut rig = Rig::new(anime(true));
    let settings = Settings {
        record_lead_seconds: 2,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    rig.ask(Message::UpdateSettings { toml });
    rig.at(0);
    rig.play((1..=30).map(|step| step * 100));
    rig.press(Action::ToggleRecording);
    rig.play((31..=45).map(|step| step * 100));
    rig.press(Action::ToggleRecording);
    rig.play([4600, 4700, 4800, 4900, 5000, 5100, 5200, 5300]);
    rig.finish();
    let length = duration_of(&rig.saved()[0]);
    assert!((3.0..=4.2).contains(&length), "{length}");
}

#[test]
fn a_recording_stops_by_itself_after_sixty_seconds() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.press(Action::ToggleRecording);
    rig.play((1..=625).map(|step| step * 100));
    assert!(rig.seen().overlays.contains(&"録画停止".to_owned()));
    rig.finish();
    let length = duration_of(&rig.saved()[0]);
    assert!((59.0..=61.0).contains(&length), "{length}");
}

#[test]
fn closing_the_window_saves_the_running_recording() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.press(Action::ToggleRecording);
    rig.play((1..=20).map(|step| step * 100));
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Closed);
    rig.set_windows(Vec::new());
    rig.at(2100);
    rig.finish();
    assert_eq!(rig.saved().len(), 1);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
}

#[test]
fn a_window_that_disappears_between_checks_saves_the_running_recording() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.press(Action::ToggleRecording);
    rig.play((1..=20).map(|step| step * 100));
    rig.set_windows(Vec::new());
    rig.at(3100);
    rig.finish();
    assert_eq!(rig.seen().notices, ["録画を保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((1.5..=2.5).contains(&length), "{length}");
    assert!(!rig.capturing());
}

#[test]
fn saving_on_an_idle_silent_window_starts_holding_it_until_the_picture_rests() {
    let mut rig = Rig::new(anime(false));
    rig.press(Action::SaveReplay);
    assert_eq!(rig.seen().notices, ["リプレイの保持を開始しました"]);
    rig.play([100, 200]);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
    rig.at(200 + 5 * 60 * 1000);
    rig.at(1300 + 5 * 60 * 1000);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
    rig.set_windows(Vec::new());
    rig.at(2400 + 5 * 60 * 1000);
    rig.press(Action::SaveReplay);
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "保存できるリプレイがありません"
    );
}

#[test]
fn a_closed_window_releases_the_capture() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Closed);
    rig.set_windows(Vec::new());
    rig.at(100);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
}

#[test]
fn a_window_that_disappears_between_checks_releases_the_capture() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.set_windows(Vec::new());
    rig.at(1100);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
}

#[test]
fn a_capture_failure_is_reported_and_retried_later() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Failed(CaptureError::Platform("lost".into())));
    rig.at(100);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["キャプチャが停止しました"]);
    rig.at(2000);
    assert!(!rig.capturing());
    rig.at(6000);
    assert!(rig.capturing());
}

#[test]
fn an_encoder_that_cannot_run_stops_the_recording_until_the_retry() {
    let mut rig = Rig::encoding_with(anime(true), "animemoria-no-such-ffmpeg");
    rig.at(0);
    rig.play([100]);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["録画が停止しました"]);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    rig.at(6000);
    assert!(rig.capturing());
}

#[test]
fn a_refused_start_leaves_nothing_running() {
    let mut rig = Rig::new(anime(true));
    rig.fake.world.lock().unwrap().refuse_audio = true;
    rig.at(0);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["キャプチャを開始できません"]);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
}

#[test]
fn a_locked_window_is_announced_and_followed() {
    let mut rig = Rig::new(vec![
        window(1, "anime", true, false),
        window(2, "memo", false, true),
    ]);
    rig.at(0);
    rig.press(Action::LockWindow);
    assert_eq!(rig.seen().overlays, ["ロック: memo"]);
    assert_eq!(
        rig.seen().statuses.last().unwrap(),
        "リプレイ稼働中 / ロック中: memo"
    );
    let state = rig.ask(Message::GetState);
    let Message::State(state) = state else {
        panic!("{state:?}");
    };
    assert_eq!(state.locked_window.as_deref(), Some("memo"));
    rig.press(Action::LockWindow);
    assert_eq!(rig.seen().overlays.last().unwrap(), "ロック解除");
    rig.resident
        .dispatch(Event::Input(Input::Tray(TrayItem::Lock)));
    assert_eq!(rig.seen().overlays.last().unwrap(), "ロック: anime");
}

#[test]
fn cycling_the_ratio_is_announced_and_remembered() {
    let mut rig = Rig::new(Vec::new());
    for _ in 0..4 {
        rig.press(Action::CycleAspect);
    }
    assert_eq!(
        rig.seen().overlays,
        [
            "比率: 16:9",
            "比率: 4:3",
            "比率: 切り出しなし",
            "比率: 自動"
        ]
    );
    let stored = Settings::load(&rig.layout.settings).unwrap();
    assert_eq!(stored, Settings::default());
}

#[test]
fn registers_only_the_shortcuts_it_can_act_on() {
    let rig = Rig::new(Vec::new());
    let registered = rig.seen().registrations[0].clone();
    assert!(registered.contains_key(&Action::Screenshot));
    assert!(registered.contains_key(&Action::OpenEditor));
}

#[test]
fn settings_from_the_screen_take_effect_at_once() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let answer = rig.ask(Message::GetSettings);
    let Message::CurrentSettings { toml } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(Settings::from_toml(&toml).unwrap(), Settings::default());

    let mut next = Settings {
        replay_seconds: 30,
        ..Settings::default()
    };
    next.shortcuts
        .insert(Action::Screenshot, "Ctrl+Alt+P".into());
    let toml = next.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
    assert_eq!(Settings::load(&rig.layout.settings).unwrap(), next);
    assert_eq!(rig.seen().registrations.len(), 2);

    rig.seen().refuse_shortcuts = true;
    let toml = Settings::default().to_toml().unwrap();
    let refused = rig.ask(Message::UpdateSettings { toml });
    assert_eq!(
        refused,
        Message::Rejected {
            reason: "taken".into()
        }
    );
    assert_eq!(Settings::load(&rig.layout.settings).unwrap(), next);

    let toml = "replay_seconds = 600".to_owned();
    let invalid = rig.ask(Message::UpdateSettings { toml });
    assert!(matches!(invalid, Message::Rejected { .. }));
}

#[test]
fn a_changed_settings_file_is_reloaded() {
    let mut rig = Rig::new(Vec::new());
    let next = Settings {
        delay_seconds: 0.3,
        ..Settings::default()
    };
    next.save(&rig.layout.settings).unwrap();
    assert_eq!(rig.ask(Message::SettingsChanged), Message::Accepted);
    let answer = rig.ask(Message::GetSettings);
    assert_eq!(
        answer,
        Message::CurrentSettings {
            toml: next.to_toml().unwrap()
        }
    );
    std::fs::write(&rig.layout.settings, "broken = [").unwrap();
    let rejected = rig.ask(Message::SettingsChanged);
    assert!(matches!(rejected, Message::Rejected { .. }));
    assert!(rig.home.path().exists());
}

#[test]
fn a_shortcut_that_cannot_be_registered_is_shown_as_a_problem() {
    let mut rig = Rig::new(Vec::new());
    rig.seen().refuse_shortcuts = true;
    let mut next = Settings::default();
    next.shortcuts
        .insert(Action::Screenshot, "Ctrl+Alt+P".into());
    let toml = next.to_toml().unwrap();
    assert!(matches!(
        rig.ask(Message::UpdateSettings { toml }),
        Message::Rejected { .. }
    ));
}

#[test]
fn an_unrelated_change_is_accepted_while_a_shortcut_is_taken() {
    let mut rig = Rig::new(Vec::new());
    rig.seen().refuse_shortcuts = true;
    let next = Settings {
        bitrate_mbps: 20,
        ..Settings::default()
    };
    let toml = next.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
}

#[test]
fn recording_from_the_tray_takes_the_held_window_when_no_window_has_focus() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play([100, 200]);
    rig.set_windows(vec![window(1, "anime", false, false)]);
    rig.at(1300);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
    rig.choose(TrayItem::Record);
    assert_eq!(rig.seen().overlays, ["録画開始"]);
}

#[test]
fn a_report_is_never_taken_for_a_window_that_only_shares_the_tab_title() {
    let folder = WindowInfo {
        browser: false,
        ..window(2, "動画再生 - エクスプローラー", false, true)
    };
    let player = window(1, "動画再生 - Google Chrome", false, false);
    let mut rig = Rig::new(vec![folder, player]);
    rig.at(0);
    let report = PlaybackReport {
        window_title: "動画再生".into(),
        playing: true,
        position_seconds: None,
        video: None,
        service: None,
        work_title: None,
        episode: None,
        confidence: None,
    };
    rig.ask(Message::Playback(report));
    rig.at(1100);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
}

#[test]
fn a_report_from_the_browser_starts_recording_a_silent_window() {
    let mut rig = Rig::new(anime(false));
    rig.at(0);
    let report = PlaybackReport {
        window_title: "anime".into(),
        playing: true,
        position_seconds: None,
        video: None,
        service: None,
        work_title: None,
        episode: None,
        confidence: None,
    };
    assert_eq!(
        rig.ask(Message::Playback(report.clone())),
        Message::Accepted
    );
    rig.at(1100);
    assert!(rig.capturing());
    let stopped = PlaybackReport {
        playing: false,
        ..report
    };
    rig.ask(Message::Playback(stopped));
    rig.at(2200);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
}

#[test]
fn opens_the_screen_on_request_and_releases_everything_on_quit() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.press(Action::OpenEditor);
    assert_eq!(rig.seen().notices, ["撮影がありません"]);
    rig.choose(TrayItem::Settings);
    rig.ask(Message::ShowEditor { capture: None });
    rig.ask(Message::ShowEditor { capture: Some(7) });
    assert_eq!(
        rig.seen().opened,
        [Screen::Settings, Screen::Settings, Screen::Capture(7)]
    );
    assert!(matches!(
        rig.ask(Message::Accepted),
        Message::Rejected { .. }
    ));
    let flow = rig
        .resident
        .dispatch(Event::Input(Input::Tray(TrayItem::Quit)));
    assert_eq!(flow, Flow::Quit);
    assert!(!rig.capturing());
}

#[test]
fn the_resident_loop_serves_events_until_told_to_quit() {
    let rig = Rig::new(Vec::new());
    let (events, inbox) = channel();
    let (reply, answer) = channel();
    events
        .send(Event::Request(Message::GetState, reply))
        .unwrap();
    events
        .send(Event::Input(Input::Tray(TrayItem::Quit)))
        .unwrap();
    run(rig.resident, &inbox);
    assert!(matches!(answer.recv().unwrap(), Message::State(_)));
}

#[test]
fn screenshots_taken_in_a_burst_get_their_own_files_and_old_candidates_are_removed() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    for _ in 0..25 {
        rig.press(Action::Screenshot);
    }
    for _ in 0..25 {
        rig.finish();
    }
    let mut saved = rig.saved_all();
    saved.sort();
    saved.dedup();
    assert_eq!(saved.len(), 25);
    assert!(saved.iter().all(|path| path.exists()));
    rig.at(1000);
    for _ in 0..25 {
        rig.finish();
    }
    while let Ok(event) = rig.inbox.recv_timeout(Duration::from_secs(1)) {
        rig.resident.dispatch(event);
    }
    assert_eq!(std::fs::read_dir(&rig.layout.cache).unwrap().count(), 20);
}

#[test]
fn the_replay_can_be_saved_as_a_gif() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play((1..=30).map(|step| step * 100));
    rig.press(Action::SaveReplayAsGif);
    rig.play([3100, 3200, 3300, 3400, 3500, 3600, 3700, 3800]);
    rig.finish();
    assert_eq!(rig.seen().notices, ["GIF を保存しました"]);
    let saved = rig.saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(&std::fs::read(&saved[0]).unwrap()[..3], b"GIF");
    let folder = saved[0].parent().unwrap();
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
}

#[test]
fn the_editor_reads_and_adds_captures_through_requests() {
    let mut rig = Rig::new(Vec::new());
    let added = rig.ask(Message::AddCapture {
        kind: "gif".into(),
        path: "made.gif".into(),
    });
    assert_eq!(added, Message::Accepted);
    let Message::Captures { captures } = rig.ask(Message::GetCaptures) else {
        panic!("captures are expected");
    };
    assert_eq!(captures[0].kind, "gif");
    let id = captures[0].id;
    let Message::CaptureFound { capture } = rig.ask(Message::GetCapture { id }) else {
        panic!("a capture is expected");
    };
    assert_eq!(capture.path, PathBuf::from("made.gif"));
    for refused in [
        Message::GetCapture { id: id + 1 },
        Message::AddCapture {
            kind: "film".into(),
            path: "x".into(),
        },
    ] {
        assert!(matches!(rig.ask(refused), Message::Rejected { .. }));
    }
    let Message::Tools(tools) = rig.ask(Message::GetTools) else {
        panic!("tools are expected");
    };
    assert_eq!(tools.encoder, "libx264");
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

#[test]
fn a_screenshot_is_cut_to_the_video_and_filed_under_the_work() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1100);
    rig.play([1200, 1300, 1400]);
    rig.press(Action::Screenshot);
    rig.finish();
    let saved = rig.saved();
    let folder = rig
        .home
        .path()
        .join("pictures/Animemoria/作品_ 第2期/第3話");
    assert_eq!(saved[0].parent(), Some(folder.as_path()));
    let (width, height, _) = grey(&saved[0]);
    assert_eq!((width, height), (320, 160));
}

#[test]
fn reports_of_a_hidden_tab_are_ignored() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    for tab in ["別のタブ", ""] {
        rig.hear(PlaybackReport {
            window_title: tab.into(),
            ..watching(true)
        });
    }
    rig.at(1100);
    assert!(!rig.capturing());
}

#[test]
fn playback_that_is_no_longer_reported_counts_as_stopped() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1100);
    assert!(rig.capturing());
    rig.at(7000);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
}

#[test]
fn the_tray_lists_recent_captures_and_opens_their_editor() {
    let mut rig = Rig::new(Vec::new());
    for number in 1..=10 {
        let path = rig
            .home
            .path()
            .join(format!("pictures/Animemoria/作品/第{number}話/a.gif"));
        rig.ask(Message::AddCapture {
            kind: "gif".into(),
            path,
        });
    }
    let recent = rig.seen().menus.last().unwrap().recent.clone();
    assert_eq!(recent.len(), 8);
    let Recent { capture, label } = recent[0].clone();
    assert_eq!(Path::new(&label), Path::new("作品/第10話/a.gif"));
    rig.choose(TrayItem::Recent(capture));
    rig.press(Action::OpenEditor);
    assert_eq!(
        rig.seen().opened,
        [Screen::Capture(capture), Screen::Capture(capture)]
    );
}

#[test]
fn a_capture_outside_the_save_folder_is_listed_by_its_name() {
    let mut rig = Rig::new(Vec::new());
    rig.ask(Message::AddCapture {
        kind: "gif".into(),
        path: "elsewhere/made.gif".into(),
    });
    assert_eq!(rig.seen().menus.last().unwrap().recent[0].label, "made.gif");
}

#[test]
fn a_chosen_file_opens_in_the_editor_and_the_save_folder_is_revealed() {
    let mut rig = Rig::new(Vec::new());
    rig.choose(TrayItem::ChooseFile);
    assert!(rig.inbox.try_recv().is_err());
    rig.seen().chosen = Some("clip.mp4".into());
    rig.choose(TrayItem::ChooseFile);
    rig.finish();
    assert_eq!(rig.seen().opened, [Screen::File("clip.mp4".into())]);

    rig.choose(TrayItem::OpenFolder);
    let folder = rig.home.path().join("pictures").join("Animemoria");
    assert_eq!(rig.seen().revealed, std::slice::from_ref(&folder));
    assert!(folder.is_dir());
}

#[test]
fn an_ordinary_screenshot_opens_no_window() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.press(Action::Screenshot);
    rig.finish();
    rig.at(1000);
    rig.finish();
    assert_eq!(rig.saved().len(), 1);
    assert!(rig.seen().opened.is_empty());
}

#[test]
fn a_capture_without_the_extension_is_filed_by_what_the_system_shows() {
    let mut rig = Rig::new(vec![window(1, "作品M 第4話 - Player", false, true)]);
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.fake.world.lock().unwrap().media = vec![MediaSession {
        title: "作品M 第4話".into(),
        artist: String::new(),
        position: Some(ms(9000)),
        playing: true,
    }];
    rig.at(0);
    rig.press(Action::Screenshot);
    rig.finish();
    let folder = rig.home.path().join("pictures/Animemoria/作品M/第4話");
    assert_eq!(rig.saved()[0].parent(), Some(folder.as_path()));
}
