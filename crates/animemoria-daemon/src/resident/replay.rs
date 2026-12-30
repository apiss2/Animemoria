use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use animemoria_capture::CaptureError;
use animemoria_gif::{GifRequest, LONGEST};
use animemoria_media::{CropRatio, EncodeSettings, Snapshot, export};

use super::{Event, Outcome, Resident};
use crate::{crop_ratio, region};

const COVERAGE_WAIT: Duration = Duration::from_secs(10);

impl Resident {
    pub(super) fn save_replay(&mut self) {
        if self.active.is_none() {
            return self.start_holding();
        }
        let Some(window) = self.active.as_ref().map(|active| active.window) else {
            return;
        };
        let path = self.reserve("mp4", window);
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let length = Duration::from_secs(u64::from(self.settings.replay_seconds));
        let snapshot = active.recorder.tail(length);
        let crop = self.replay_crop(active.window);
        self.write_video(snapshot, crop, path, Outcome::Replay);
    }

    pub(super) fn save_replay_gif(&mut self) {
        if self.active.is_none() {
            return self.start_holding();
        }
        let Some(window) = self.active.as_ref().map(|active| active.window) else {
            return;
        };
        let path = self.reserve("gif", window);
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let replay = Duration::from_secs(u64::from(self.settings.replay_seconds));
        let snapshot = active.recorder.tail(replay.min(LONGEST));
        let crop = self.replay_crop(active.window);
        let settings = self.encode_settings();
        let events = self.events.clone();
        self.shell.osd.show("GIF を作成中");
        thread::spawn(move || {
            let saved = write_gif(&settings, snapshot, crop, &path).map(|()| path);
            events.send(Event::Done(Outcome::Gif(saved))).ok();
        });
    }

    fn start_holding(&mut self) {
        match self.pin_target() {
            Ok(()) => self.notify(
                "リプレイの保持を開始しました",
                "もう一度押すと、ここからの映像を保存します",
            ),
            Err(error) => self.report("保存できるリプレイがありません", &error.to_string()),
        }
    }

    pub(super) fn pin_target(&mut self) -> Result<(), CaptureError> {
        let now = self.platform.desktop.now()?;
        self.refresh_windows()?;
        let held = self.replay.window().filter(|&id| self.title(id).is_some());
        let window = self
            .target(now)
            .or(held)
            .ok_or(CaptureError::WindowNotFound)?;
        self.pin(window, now);
        Ok(())
    }

    pub(super) fn write_video(
        &self,
        snapshot: Snapshot,
        crop: Option<CropRatio>,
        path: PathBuf,
        outcome: fn(Result<PathBuf, String>) -> Outcome,
    ) {
        let settings = self.encode_settings();
        let events = self.events.clone();
        thread::spawn(move || {
            let saved = snapshot
                .wait(COVERAGE_WAIT)
                .and_then(|clips| {
                    if let Some(directory) = path.parent() {
                        std::fs::create_dir_all(directory)?;
                    }
                    export(&settings, &clips, crop, &path)
                })
                .map(|()| path)
                .map_err(|error| error.to_string());
            events.send(Event::Done(outcome(saved))).ok();
        });
    }

    pub(super) fn replay_crop(&self, window: u64) -> Option<CropRatio> {
        let frame = self.raw.select(Duration::MAX, Duration::ZERO)?;
        let geometry = self.platform.desktop.geometry(window).ok();
        let video = self.video_box(window);
        let shown = region(frame, geometry, video.as_ref(), self.settings.aspect);
        crop_ratio(shown, frame.width, frame.height)
    }
}

fn write_gif(
    settings: &EncodeSettings,
    snapshot: Snapshot,
    crop: Option<CropRatio>,
    path: &Path,
) -> Result<(), String> {
    let clips = snapshot.wait(COVERAGE_WAIT).map_err(|e| e.to_string())?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    }
    let video = path.with_extension("gif.mp4");
    export(settings, &clips, crop, &video).map_err(|e| e.to_string())?;
    let request = GifRequest::new(settings.ffmpeg.clone(), video.clone());
    let made = animemoria_gif::export(&request, path).map_err(|e| e.to_string());
    std::fs::remove_file(&video).map_err(|e| e.to_string())?;
    made.map(|_| ())
}
