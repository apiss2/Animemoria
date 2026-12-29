use std::path::Path;
use std::thread;
use std::time::Duration;

use animemoria_media::{CropRatio, export};

use super::{Event, Outcome, Resident};
use crate::{capture_path, crop_ratio, region};

const COVERAGE_WAIT: Duration = Duration::from_secs(10);

impl Resident {
    pub(super) fn save_replay(&mut self) {
        let Some(active) = self.active.as_ref() else {
            return self.notify(
                "保存できるリプレイがありません",
                "再生中の映像を待っています",
            );
        };
        let length = Duration::from_secs(u64::from(self.settings.replay_seconds));
        let snapshot = active.recorder.tail(length);
        let crop = self.replay_crop(active.window);
        let settings = self.encode_settings();
        let path = capture_path(&self.save_root(), (self.clock)(), "mp4", Path::exists);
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
            events.send(Event::Done(Outcome::Replay(saved))).ok();
        });
    }

    fn replay_crop(&self, window: u64) -> Option<CropRatio> {
        let frame = self.raw.select(Duration::MAX, Duration::ZERO)?;
        let geometry = self.platform.desktop.geometry(window).ok();
        let shown = region(frame, geometry, self.settings.aspect);
        crop_ratio(shown, frame.width, frame.height)
    }
}
