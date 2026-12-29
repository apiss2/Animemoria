use std::sync::mpsc::Receiver;
use std::time::Duration;

use animemoria_capture::{
    APPLICATION_AUDIO, CaptureError, CaptureEvent, CaptureSession, EventSink, WindowInfo,
};
use animemoria_core::{
    DEFAULT_HOLD, Playback, ReplayCommand, ReplayEvent, ReplayState, WindowState,
};
use animemoria_media::{EncodeSettings, MediaError, RawFrame, Recorder, VideoFormat};

use super::Resident;
use crate::choose_target;

const POLL: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_secs(5);
const EVENT_QUEUE: usize = 64;
const RETAINED: Duration = Duration::from_secs(60);

pub(crate) struct Active {
    pub window: u64,
    pub recorder: Recorder,
    sessions: Vec<Box<dyn CaptureSession>>,
    events: Receiver<CaptureEvent>,
}

impl Resident {
    pub(super) fn poll(&mut self, now: Duration) {
        if self.polled.is_some_and(|at| now < at + POLL) {
            return;
        }
        self.polled = Some(now);
        if let Err(error) = self.refresh_windows() {
            return self.report("ウィンドウを調べられません", &error.to_string());
        }
        self.unpin_still_picture(now);
        for event in self.observations(now) {
            self.apply(event, now);
        }
    }

    pub(super) fn refresh_windows(&mut self) -> Result<(), CaptureError> {
        let own = [Some(std::process::id()), self.shell.ui.process_id()];
        let mut windows = self.platform.desktop.windows()?;
        windows.retain(|w| !own.contains(&Some(w.process_id)));
        self.playback
            .retain(|id, _| windows.iter().any(|w| w.id == *id));
        self.locked = self.locked.filter(|id| windows.iter().any(|w| w.id == *id));
        self.pinned = self.pinned.filter(|id| windows.iter().any(|w| w.id == *id));
        self.windows = windows;
        Ok(())
    }

    pub(super) fn states(&self) -> Vec<WindowState> {
        self.windows
            .iter()
            .map(|w| {
                let playback = self.playback.get(&w.id).copied();
                w.state(playback.unwrap_or(Playback::Unknown))
            })
            .collect()
    }

    pub(super) fn target(&self, now: Duration) -> Option<u64> {
        let chosen = self.locked.or(self.pinned);
        choose_target(&self.states(), chosen, self.replay.window(), now)
    }

    pub(super) fn focused(&self) -> Option<u64> {
        self.windows.iter().find(|w| w.active).map(|w| w.id)
    }

    fn observations(&self, now: Duration) -> Vec<ReplayEvent> {
        let states = self.states();
        let pinned = self.pinned;
        let playing = |id: u64| {
            states
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.audible || w.playback == Playback::Playing || pinned == Some(id))
        };
        let mut events = Vec::new();
        if let Some(window) = self.replay.window() {
            events.extend(match playing(window) {
                None => Some(ReplayEvent::Closed { window }),
                Some(false) => Some(ReplayEvent::Paused { window, at: now }),
                Some(true) => None,
            });
        }
        if let Some(window) = self.target(now).filter(|&id| playing(id) == Some(true)) {
            events.push(ReplayEvent::Playing { window });
        }
        events.push(ReplayEvent::Tick { at: now });
        events
    }

    pub(super) fn pin(&mut self, window: u64, now: Duration) {
        self.pinned = Some(window);
        self.blocked_until = Duration::ZERO;
        self.apply(ReplayEvent::Playing { window }, now);
    }

    fn unpin_still_picture(&mut self, now: Duration) {
        if self.recording.is_some() {
            return;
        }
        let changed = self.raw.select(Duration::MAX, Duration::ZERO).map(|f| f.at);
        if changed.is_some_and(|at| now >= at + DEFAULT_HOLD) {
            self.pinned = None;
        }
    }

    fn apply(&mut self, event: ReplayEvent, now: Duration) {
        if matches!(event, ReplayEvent::Playing { .. }) && now < self.blocked_until {
            return;
        }
        for command in self.replay.handle(event) {
            match command {
                ReplayCommand::Start { window } => self.start(window, now),
                ReplayCommand::Release { .. } => self.abandon_capture(),
            }
        }
        if matches!(self.replay.state(), ReplayState::Holding { .. }) {
            self.record_with(Recorder::seal);
        }
    }

    fn start(&mut self, window: u64, now: Duration) {
        match self.open_capture(window) {
            Ok(active) => self.active = Some(active),
            Err(error) => self.fail(now, "キャプチャを開始できません", &error.to_string()),
        }
    }

    fn open_capture(&self, window: u64) -> Result<Active, CaptureError> {
        let process = self
            .windows
            .iter()
            .find(|w| w.id == window)
            .map(|w: &WindowInfo| w.process_id)
            .ok_or(CaptureError::WindowNotFound)?;
        let (sink, events) = EventSink::channel(EVENT_QUEUE);
        let video = self.platform.video.start(window, sink.session())?;
        let audio = self.platform.audio.start(process, sink);
        match audio {
            Ok(audio) => Ok(Active {
                window,
                recorder: self.recorder(),
                sessions: vec![video, audio],
                events,
            }),
            Err(error) => {
                stop(vec![video]);
                Err(error)
            }
        }
    }

    pub(super) fn recorder(&self) -> Recorder {
        let bytes_per_second = u64::from(self.settings.bitrate_mbps) * 125_000;
        let settings = self.encode_settings();
        let limit = bytes_per_second * (RETAINED.as_secs() + 2) * 3 / 2;
        Recorder::new(
            settings,
            RETAINED,
            usize::try_from(limit).unwrap_or(usize::MAX),
        )
    }

    pub(super) fn encode_settings(&self) -> EncodeSettings {
        EncodeSettings {
            ffmpeg: self.ffmpeg.clone(),
            encoder: self.encoder,
            bitrate_mbps: self.settings.bitrate_mbps,
            audio: APPLICATION_AUDIO,
        }
    }

    pub(super) fn drain(&mut self) {
        while let Some(event) = self
            .active
            .as_ref()
            .and_then(|active| active.events.try_recv().ok())
        {
            self.capture_event(event);
        }
    }

    fn capture_event(&mut self, event: CaptureEvent) {
        let recording = matches!(self.replay.state(), ReplayState::Running { .. });
        match event {
            CaptureEvent::Video { at, format, pixels } => {
                self.keep(at, format, &pixels);
                if recording {
                    self.record_with(|r| r.push_video(at, format, pixels));
                }
            }
            CaptureEvent::Audio { at, samples } if recording => {
                self.record_with(|r| r.push_audio(at, &samples));
            }
            CaptureEvent::Audio { .. } | CaptureEvent::Resized { .. } => {}
            CaptureEvent::Closed => self.closed(),
            CaptureEvent::Failed(error) => {
                let now = self.polled.unwrap_or_default();
                self.fail(now, "キャプチャが停止しました", &error.to_string());
            }
        }
    }

    fn keep(&mut self, at: Duration, format: VideoFormat, pixels: &[u8]) {
        self.raw.push(RawFrame {
            at,
            width: format.width,
            height: format.height,
            layout: format.layout,
            pixels: pixels.into(),
        });
    }

    fn closed(&mut self) {
        self.record_with(Recorder::seal);
        self.stop_recording();
        self.pinned = None;
        if let Some(window) = self.replay.window() {
            self.replay.handle(ReplayEvent::Closed { window });
        }
        self.stop_capture();
    }

    pub(super) fn tick(&mut self, now: Duration) {
        let running = matches!(self.replay.state(), ReplayState::Running { .. });
        if !running || self.ticked.is_some_and(|at| now < at + TICK) {
            return;
        }
        self.ticked = Some(now);
        self.record_with(|r| r.tick(now));
    }

    fn record_with(&mut self, step: impl FnOnce(&mut Recorder) -> Result<(), MediaError>) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        if let Err(error) = step(&mut active.recorder) {
            let now = self.polled.unwrap_or_default();
            self.fail(now, "録画が停止しました", &error.to_string());
        }
    }

    fn fail(&mut self, now: Duration, title: &str, error: &str) {
        self.blocked_until = now + RETRY;
        self.release();
        self.report(title, error);
    }

    pub(super) fn release(&mut self) {
        self.closed();
    }

    fn abandon_capture(&mut self) {
        if self.recording.is_some() {
            self.record_with(Recorder::seal);
            self.stop_recording();
        }
        self.stop_capture();
    }

    fn stop_capture(&mut self) {
        self.raw = Default::default();
        if let Some(active) = self.active.take() {
            stop(active.sessions);
        }
    }
}

pub(super) fn stop(sessions: Vec<Box<dyn CaptureSession>>) {
    for session in sessions {
        if let Err(error) = session.stop() {
            tracing::warn!(%error, "capture did not stop cleanly");
        }
    }
}
