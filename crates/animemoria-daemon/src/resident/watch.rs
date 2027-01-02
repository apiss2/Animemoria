use std::sync::mpsc::Receiver;
use std::time::Duration;

use animemoria_capture::{
    APPLICATION_AUDIO, CaptureError, CaptureEvent, CaptureSession, EventSink,
};
use animemoria_core::{
    DEFAULT_HOLD, Playback, ReplayCommand, ReplayEvent, ReplayState, WindowState,
};
use animemoria_ipc::VideoBox;
use animemoria_media::{
    CropRatio, EncodeSettings, MediaError, RawFrame, RawFrameRing, Recorder, VideoFormat,
};

use super::Resident;

#[derive(Default)]
pub(crate) struct Capturing {
    pub active: Option<Active>,
    pub frames: RawFrameRing,
}

impl Capturing {
    fn stop(&mut self) {
        self.frames.clear();
        if let Some(active) = self.active.take() {
            stop(active.sessions);
        }
    }
}

pub(crate) struct Framed {
    pub key: (u32, u32, Option<VideoBox>),
    pub crop: Option<CropRatio>,
}

pub(crate) struct Active {
    pub window: u64,
    pub framed: Option<Framed>,
    pub recorder: Recorder,
    sessions: Vec<Box<dyn CaptureSession>>,
    events: Receiver<CaptureEvent>,
}

impl Resident {
    pub(super) fn poll(&mut self, now: Duration) {
        const POLL: Duration = Duration::from_secs(1);
        if self.polled.is_some_and(|at| now < at + POLL) {
            return;
        }
        self.polled = Some(now);
        let known = self.denied;
        match self.refresh_windows() {
            Ok(()) => {}
            Err(CaptureError::PermissionDenied) if known => return,
            Err(error @ CaptureError::PermissionDenied) => {
                return self.report("ウィンドウを調べられません", &error.to_string());
            }
            Err(error) => return tracing::warn!(%error, "windows cannot be listed"),
        }
        self.drop_unchanged_hold(now);
        self.drop_outranked_hold(now);
        for event in self.observations(now) {
            if let Err(error) = self.apply(event, now) {
                tracing::warn!(%error, "capture cannot be started");
            }
        }
    }

    pub(super) fn refresh_windows(&mut self) -> Result<(), CaptureError> {
        let mut own = self.shell.ui.process_ids();
        own.push(std::process::id());
        let found = self.platform.desktop.windows();
        let denied = matches!(found, Err(CaptureError::PermissionDenied));
        if std::mem::replace(&mut self.denied, denied) && found.is_ok() {
            self.problem = None;
        }
        let mut windows = found?;
        windows.retain(|w| !own.contains(&w.process_id));
        self.windows.refresh(windows);
        Ok(())
    }

    pub(super) fn target(&self, now: Duration) -> Option<u64> {
        self.ranked(now, self.windows.held_by_hand())
    }

    pub(super) fn shown_target(&self, now: Duration) -> Option<u64> {
        self.ranked(now, None)
    }

    fn ranked(&self, now: Duration, held: Option<u64>) -> Option<u64> {
        let recorded = self.recorded();
        choose_target(&self.states(now), recorded, held, self.replay.window())
    }

    fn recorded(&self) -> Option<u64> {
        self.recording
            .as_ref()
            .and(self.live.active.as_ref())
            .map(|active| active.window)
    }

    fn followed(&self, now: Duration, states: &[WindowState]) -> Option<u64> {
        let paused = self.replay.window().filter(|&id| !self.plays(states, id));
        let process = |id: u64| self.windows.find(id).map(|w| w.process_id);
        let open: Vec<WindowState> = states
            .iter()
            .copied()
            .filter(|w| !self.windows.resting(w.id, now))
            .filter(|w| {
                paused.is_none_or(|paused| {
                    w.id == paused
                        || w.playback != Playback::Unknown
                        || process(w.id) != process(paused)
                })
            })
            .collect();
        let recorded = self.recorded();
        let held = self.windows.held_by_hand();
        choose_target(&open, recorded, held, self.replay.window())
    }

    fn plays(&self, states: &[WindowState], id: u64) -> bool {
        states.iter().any(|w| {
            w.id == id
                && (self.windows.held_by_hand() == Some(id)
                    || match w.playback {
                        Playback::Playing => true,
                        Playback::StoppedAt(_) => false,
                        Playback::Unknown => w.audible,
                    })
        })
    }

    fn observations(&self, now: Duration) -> Vec<ReplayEvent> {
        let states = self.states(now);
        let mut events = Vec::new();
        if let Some(window) = self.replay.window() {
            if !states.iter().any(|w| w.id == window) {
                events.push(ReplayEvent::Closed { window });
            } else if !self.plays(&states, window) {
                events.push(ReplayEvent::Paused { window, at: now });
            }
        }
        let next = self.followed(now, &states);
        if let Some(window) = next.filter(|&id| self.plays(&states, id)) {
            events.push(ReplayEvent::Playing { window });
        }
        events.push(ReplayEvent::Tick { at: now });
        events
    }

    pub(super) fn hold(&mut self, window: u64, now: Duration) -> Result<(), CaptureError> {
        self.windows.hold_by_hand(window);
        self.apply(ReplayEvent::Playing { window }, now)
    }

    fn drop_unchanged_hold(&mut self, now: Duration) {
        if self.recording.is_some() {
            return;
        }
        let changed = self.live.frames.select(Duration::MAX, Duration::ZERO);
        let changed = changed.map(|f| f.at);
        if changed.is_some_and(|at| now >= at + DEFAULT_HOLD) {
            self.windows.drop_hold();
        }
    }

    fn drop_outranked_hold(&mut self, now: Duration) {
        let Some(held) = self.windows.held_by_hand() else {
            return;
        };
        let outranked = self
            .states(now)
            .iter()
            .any(|w| w.id != held && (w.playback == Playback::Playing || w.audible));
        if self.recording.is_none() && outranked {
            self.windows.drop_hold();
        }
    }

    fn apply(&mut self, event: ReplayEvent, now: Duration) -> Result<(), CaptureError> {
        let mut started = Ok(());
        for command in self.replay.handle(event) {
            match command {
                ReplayCommand::Start { window } => started = self.start(window, now),
                ReplayCommand::Release { .. } => self.abandon_capture(),
            }
        }
        if matches!(self.replay.state(), ReplayState::Holding { .. }) {
            self.record_with(Recorder::seal);
        }
        started
    }

    fn start(&mut self, window: u64, now: Duration) -> Result<(), CaptureError> {
        match self.open_capture(window) {
            Ok(active) => {
                self.live.active = Some(active);
                Ok(())
            }
            Err(error) => {
                self.windows.failed(window, now);
                self.release();
                Err(error)
            }
        }
    }

    fn open_capture(&self, window: u64) -> Result<Active, CaptureError> {
        const EVENT_QUEUE: usize = 64;
        let process = self
            .windows
            .find(window)
            .map(|w| w.process_id)
            .ok_or(CaptureError::WindowNotFound)?;
        let (sink, events) = EventSink::channel(EVENT_QUEUE);
        let video = self.platform.video.start(window, sink.session())?;
        let audio = self.platform.audio.start(process, sink);
        match audio {
            Ok(audio) => Ok(Active {
                window,
                framed: None,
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
        const RETAINED: Duration = Duration::from_secs(60);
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
            .live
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
                    let crop = self.framing();
                    self.record_with(|r| r.push_video(at, format, pixels, crop));
                }
            }
            CaptureEvent::Audio { at, samples } if recording => {
                self.record_with(|r| r.push_audio(at, &samples));
            }
            CaptureEvent::Audio { .. } | CaptureEvent::Resized { .. } => {}
            CaptureEvent::Closed => self.closed(),
            CaptureEvent::Failed(error) => {
                self.fail("キャプチャが停止しました", &error.to_string());
            }
        }
    }

    fn keep(&mut self, at: Duration, format: VideoFormat, pixels: &[u8]) {
        self.live.frames.push(RawFrame {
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
        self.windows.drop_hold();
        if let Some(window) = self.replay.window() {
            self.replay.handle(ReplayEvent::Closed { window });
        }
        self.live.stop();
    }

    pub(super) fn tick(&mut self, now: Duration) {
        const TICK: Duration = Duration::from_millis(100);
        let running = matches!(self.replay.state(), ReplayState::Running { .. });
        if !running || self.ticked.is_some_and(|at| now < at + TICK) {
            return;
        }
        self.ticked = Some(now);
        self.record_with(|r| r.tick(now));
    }

    pub(super) fn record_with(
        &mut self,
        step: impl FnOnce(&mut Recorder) -> Result<(), MediaError>,
    ) {
        let Some(active) = self.live.active.as_mut() else {
            return;
        };
        if let Err(error) = step(&mut active.recorder) {
            self.fail("録画が停止しました", &error.to_string());
        }
    }

    fn fail(&mut self, title: &str, error: &str) {
        let recording = self.recording.is_some();
        if let Some(active) = self.live.active.as_ref() {
            let now = self.polled.unwrap_or_default();
            self.windows.failed(active.window, now);
        }
        self.release();
        if recording {
            self.report(title, error);
        } else {
            tracing::warn!(error, "{title}");
        }
    }

    pub(super) fn release(&mut self) {
        self.closed();
    }

    fn abandon_capture(&mut self) {
        if self.recording.is_some() {
            self.record_with(Recorder::seal);
            self.stop_recording();
        }
        self.live.stop();
    }
}

pub(super) fn stop(sessions: Vec<Box<dyn CaptureSession>>) {
    for session in sessions {
        if let Err(error) = session.stop() {
            tracing::warn!(%error, "capture did not stop cleanly");
        }
    }
}

pub(crate) fn choose_target(
    windows: &[WindowState],
    recorded: Option<u64>,
    held: Option<u64>,
    current: Option<u64>,
) -> Option<u64> {
    let find = |id: Option<u64>| windows.iter().find(|w| Some(w.id) == id);
    let best = |wanted: fn(&WindowState) -> bool| {
        windows
            .iter()
            .filter(|w| wanted(w))
            .min_by_key(|w| (!w.active, Some(w.id) != current))
    };
    find(recorded)
        .or_else(|| best(|w| w.playback == Playback::Playing))
        .or_else(|| best(|w| w.audible))
        .or_else(|| find(held))
        .or_else(|| windows.iter().find(|w| w.active))
        .map(|w| w.id)
}
