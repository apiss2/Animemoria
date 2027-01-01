use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use animemoria_capture::CaptureError;
use animemoria_core::CaptureKind;
use animemoria_media::{CropRatio, Snapshot, export};

use super::watch::Framed;
use super::{Event, Outcome, Resident};
use crate::region::{crop_ratio, region};

impl Resident {
    pub(super) fn save_replay(&mut self) {
        if self.live.active.is_none() {
            return self.start_holding();
        }
        let Some(window) = self.live.active.as_ref().map(|active| active.window) else {
            return;
        };
        let path = self.reserve("mp4", window);
        let Some(active) = self.live.active.as_ref() else {
            return;
        };
        let length = Duration::from_secs(u64::from(self.settings.replay_seconds));
        let snapshot = active.recorder.tail(length);
        let window = active.window;
        self.saving_started(CaptureKind::Replay);
        self.write_video(snapshot, window, path, Outcome::Replay);
        if self.recording.is_none() {
            self.windows.drop_hold();
        }
    }

    fn start_holding(&mut self) {
        match self.hold_target() {
            Ok(()) => self.notify(
                "リプレイの保持を開始しました",
                "もう一度押すと、ここからの映像を保存します",
                None,
            ),
            Err(error) => self.report("保存できるリプレイがありません", &error.to_string()),
        }
    }

    pub(super) fn hold_target(&mut self) -> Result<(), CaptureError> {
        let now = self.platform.desktop.now()?;
        self.platform.desktop.retry_access();
        self.refresh_windows()?;
        let replaying = self
            .replay
            .window()
            .filter(|&id| self.windows.find(id).is_some());
        let window = self
            .target(now)
            .or(replaying)
            .ok_or(CaptureError::WindowNotFound)?;
        self.hold(window, now);
        Ok(())
    }

    pub(super) fn write_video(
        &self,
        snapshot: Snapshot,
        window: u64,
        path: PathBuf,
        outcome: fn(Result<PathBuf, String>) -> Outcome,
    ) {
        const COVERAGE_WAIT: Duration = Duration::from_secs(10);
        let settings = self.encode_settings();
        let events = self.events.clone();
        let current = self.live.frames.select(Duration::MAX, Duration::ZERO);
        let current = current.map(|frame| (frame.width & !1, frame.height & !1));
        let crop = self.replay_crop(window);
        thread::spawn(move || {
            let saved = snapshot
                .wait(COVERAGE_WAIT)
                .and_then(|mut clips| {
                    if let Some(last) = clips.last_mut()
                        && current == Some((last.info.width, last.info.height))
                    {
                        last.info.crop = crop;
                    }
                    if let Some(directory) = path.parent() {
                        std::fs::create_dir_all(directory)?;
                    }
                    export(&settings, &clips, &path)
                })
                .map(|()| path)
                .map_err(|error| error.to_string());
            events.send(Event::Done(outcome(saved))).ok();
        });
    }

    pub(super) fn framing(&mut self) -> Option<CropRatio> {
        let window = self.live.active.as_ref()?.window;
        let frame = self.live.frames.select(Duration::MAX, Duration::ZERO)?;
        let video = self.video_box(window);
        let key = (frame.width, frame.height, video, self.settings.aspect);
        let known = self.live.active.as_ref()?.framed.as_ref();
        if let Some(framed) = known.filter(|framed| framed.key == key) {
            return framed.crop;
        }
        let crop = self.replay_crop(window);
        self.live.active.as_mut()?.framed = Some(Framed { key, crop });
        crop
    }

    fn replay_crop(&self, window: u64) -> Option<CropRatio> {
        let frame = self.live.frames.select(Duration::MAX, Duration::ZERO)?;
        let geometry = self.platform.desktop.geometry(window).ok();
        let video = self.video_box(window);
        let shown = region(frame, geometry, video.as_ref(), self.settings.aspect);
        crop_ratio(shown, frame.width, frame.height)
    }
}
