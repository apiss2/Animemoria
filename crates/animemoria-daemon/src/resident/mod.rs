mod control;
mod library;
mod recording;
mod replay;
mod screenshot;
mod viewing;
mod watch;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use animemoria_capture::{AudioSource, CaptureError, Desktop, VideoSource, WindowInfo};
use animemoria_core::{
    Action, CaptureKind, DEFAULT_HOLD, EditMode, History, HistoryError, Replay, ReplayState,
    Settings, SettingsError, Viewing,
};
use animemoria_ipc::Message;
use animemoria_media::{MediaError, RawFrameRing, VideoEncoder};
use chrono::{DateTime, Local};
use thiserror::Error;

use crate::{Layout, MediaSessions, Shell, capture_path};

use recording::Recording;
use screenshot::Pending;
use viewing::Heard;
use watch::Active;

const ACTIVE_WAIT: Duration = Duration::from_millis(5);
const IDLE_WAIT: Duration = Duration::from_millis(100);

#[derive(Debug, Error)]
pub enum ResidentError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    History(#[from] HistoryError),
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub enum Input {
    Shortcut(Action, Instant),
    ToggleLock,
    OpenSettings,
    ToggleRecording,
    Quit,
}

pub enum Event {
    Input(Input),
    Request(Message, Sender<Message>),
    Done(Outcome),
}

pub enum Outcome {
    Screenshot {
        ticket: u64,
        saved: Result<PathBuf, String>,
    },
    Replay(Result<PathBuf, String>),
    Recording(Result<PathBuf, String>),
    Gif(Result<PathBuf, String>),
    Cached {
        capture: i64,
        directory: PathBuf,
        written: Result<u64, String>,
    },
    Evicted(Result<(), String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

pub struct Platform {
    pub desktop: Box<dyn Desktop>,
    pub video: Box<dyn VideoSource>,
    pub audio: Box<dyn AudioSource>,
    pub media: Box<dyn MediaSessions>,
}

pub struct Setup {
    pub platform: Platform,
    pub shell: Shell,
    pub layout: Layout,
    pub ffmpeg: PathBuf,
    pub encoder: VideoEncoder,
    pub clock: Box<dyn Fn() -> DateTime<Local>>,
    pub events: Sender<Event>,
}

pub struct Resident {
    platform: Platform,
    shell: Shell,
    layout: Layout,
    ffmpeg: PathBuf,
    encoder: VideoEncoder,
    clock: Box<dyn Fn() -> DateTime<Local>>,
    events: Sender<Event>,
    settings: Settings,
    history: History,
    replay: Replay,
    active: Option<Active>,
    raw: RawFrameRing,
    windows: Vec<WindowInfo>,
    heard: HashMap<u64, Heard>,
    locked: Option<u64>,
    pinned: Option<u64>,
    recording: Option<Recording>,
    polled: Option<Duration>,
    ticked: Option<Duration>,
    blocked_until: Duration,
    pending: Vec<Pending>,
    shots: u64,
    status: String,
    problem: Option<String>,
    reserved: BTreeMap<PathBuf, Viewing>,
}

impl Resident {
    pub fn new(setup: Setup) -> Result<Self, ResidentError> {
        setup.layout.create()?;
        let settings = Settings::load(&setup.layout.settings)?;
        let history = History::open(&setup.layout.history)?;
        let mut resident = Self {
            platform: setup.platform,
            shell: setup.shell,
            layout: setup.layout,
            ffmpeg: setup.ffmpeg,
            encoder: setup.encoder,
            clock: setup.clock,
            events: setup.events,
            settings,
            history,
            replay: Replay::new(DEFAULT_HOLD),
            active: None,
            raw: RawFrameRing::new(),
            windows: Vec::new(),
            heard: HashMap::new(),
            locked: None,
            pinned: None,
            recording: None,
            polled: None,
            ticked: None,
            blocked_until: Duration::ZERO,
            pending: Vec::new(),
            shots: 0,
            status: String::new(),
            problem: None,
            reserved: BTreeMap::new(),
        };
        if let Err(error) = resident.shell.shortcuts.register(&resident.supported()) {
            resident.report("ショートカットを登録できません", &error);
        }
        resident.show_status();
        Ok(resident)
    }

    pub fn dispatch(&mut self, event: Event) -> Flow {
        match event {
            Event::Input(Input::Quit) => {
                self.release();
                return Flow::Quit;
            }
            Event::Input(input) => self.input(input),
            Event::Request(request, reply) => {
                let answer = self.answer(request);
                reply.send(answer).ok();
            }
            Event::Done(outcome) => self.finish(outcome),
        }
        self.show_status();
        Flow::Continue
    }

    pub fn advance(&mut self) {
        let now = match self.platform.desktop.now() {
            Ok(now) => now,
            Err(error) => return self.report("時刻を取得できません", &error.to_string()),
        };
        self.drain();
        self.poll(now);
        self.tick(now);
        self.limit_recording();
        self.collect_candidates(now);
        self.show_status();
    }

    fn input(&mut self, input: Input) {
        match input {
            Input::Shortcut(action, pressed) => self.shortcut(action, pressed),
            Input::ToggleLock => self.toggle_lock(self.replay.window()),
            Input::OpenSettings => self.open_ui(None),
            Input::ToggleRecording => self.toggle_recording(),
            Input::Quit => {}
        }
    }

    fn shortcut(&mut self, action: Action, pressed: Instant) {
        match action {
            Action::Screenshot => self.screenshot(pressed),
            Action::SaveReplay => self.save_replay(),
            Action::CycleAspect => self.cycle_aspect(),
            Action::LockWindow => self.toggle_lock(self.focused()),
            Action::OpenEditor => self.open_ui(None),
            Action::ToggleRecording => self.toggle_recording(),
            Action::SaveReplayAsGif => self.save_replay_gif(),
            Action::Bookmark => self.bookmark(),
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Screenshot { ticket, saved } => self.screenshot_saved(ticket, saved),
            Outcome::Replay(Ok(path)) => {
                self.saved(CaptureKind::Replay, &path, "リプレイを保存しました");
            }
            Outcome::Gif(Ok(path)) => self.saved(CaptureKind::Gif, &path, "GIF を保存しました"),
            Outcome::Gif(Err(error)) => self.report("GIF を保存できません", &error),
            Outcome::Replay(Err(error)) => self.report("リプレイを保存できません", &error),
            Outcome::Recording(Ok(path)) => {
                self.saved(CaptureKind::Recording, &path, "録画を保存しました");
            }
            Outcome::Recording(Err(error)) => self.report("録画を保存できません", &error),
            Outcome::Cached {
                capture,
                directory,
                written,
            } => self.candidates_written(capture, &directory, written),
            Outcome::Evicted(Ok(())) => {}
            Outcome::Evicted(Err(error)) => self.report("候補フレームを削除できません", &error),
        }
    }

    fn reserve(&mut self, extension: &str, window: u64) -> PathBuf {
        let viewing = self.viewing(window);
        let taken = |path: &Path| path.exists() || self.reserved.contains_key(path);
        let root = self.save_root();
        let time = (self.clock)();
        let path = capture_path(&root, viewing.work.as_ref(), time, extension, taken);
        self.reserved.insert(path.clone(), viewing);
        path
    }

    fn saved(&mut self, kind: CaptureKind, path: &Path, title: &str) {
        let capture = self.record(kind, path);
        self.notify(title, &path.display().to_string());
        self.edit_now(capture);
    }

    fn edit_now(&mut self, capture: Option<i64>) {
        if self.settings.edit_mode == EditMode::Immediately {
            self.open_ui(capture);
        }
    }

    fn record(&mut self, kind: CaptureKind, path: &Path) -> Option<i64> {
        let created = (self.clock)().timestamp_millis();
        let viewing = self.reserved.get(path).cloned().unwrap_or_default();
        match self.history.record(kind, path, created, &viewing) {
            Ok(id) => Some(id),
            Err(error) => {
                self.report("履歴を記録できません", &error.to_string());
                None
            }
        }
    }

    fn notify(&self, title: &str, body: &str) {
        self.shell.notifier.notify(title, body);
    }

    fn report(&mut self, title: &str, error: &str) {
        tracing::error!(error, "{title}");
        self.problem = Some(format!("{title}: {error}"));
        self.notify(title, error);
    }

    fn open_ui(&mut self, capture: Option<i64>) {
        if let Err(error) = self.shell.ui.open(capture) {
            self.report("画面を開けません", &error.to_string());
        }
    }

    fn title(&self, window: u64) -> Option<String> {
        self.windows
            .iter()
            .find(|w| w.id == window)
            .map(|w| w.title.clone())
    }

    fn show_status(&mut self) {
        let mut status = match self.replay.state() {
            ReplayState::Idle => "待機中",
            ReplayState::Running { .. } => "リプレイ稼働中",
            ReplayState::Holding { .. } => "リプレイ保持中",
        }
        .to_owned();
        if let Some(seconds) = self.recording_seconds() {
            status = format!("録画中 {seconds}秒");
        }
        if let Some(title) = self.locked.and_then(|id| self.title(id)) {
            status += &format!(" / ロック中: {title}");
        }
        if status != self.status {
            self.shell.tray.status(&status);
            self.status = status;
        }
    }
}

pub fn run(mut resident: Resident, events: &Receiver<Event>) {
    loop {
        let wait = if resident.active.is_some() {
            ACTIVE_WAIT
        } else {
            IDLE_WAIT
        };
        let flow = match events.recv_timeout(wait) {
            Ok(event) => resident.dispatch(event),
            Err(RecvTimeoutError::Timeout) => Flow::Continue,
            Err(RecvTimeoutError::Disconnected) => Flow::Quit,
        };
        if flow == Flow::Quit {
            return;
        }
        resident.advance();
    }
}

impl Resident {
    pub fn replay_state(&self) -> ReplayState {
        self.replay.state()
    }
}
