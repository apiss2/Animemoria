use std::time::Duration;

use animemoria_core::CaptureKind;

use super::{Outcome, Resident};

pub(crate) struct Recording {
    from: Duration,
}

impl Recording {
    const LONGEST: Duration = Duration::from_secs(60);
}

impl Resident {
    pub(super) fn toggle_recording(&mut self) {
        if self.recording.is_some() {
            return self.stop_recording();
        }
        if let Err(error) = self.hold_target() {
            return self.report("録画を開始できません", &error.to_string());
        }
        let Some(active) = self.live.active.as_ref() else {
            return;
        };
        let lead = Duration::from_secs(u64::from(self.settings.record_lead_seconds));
        self.recording = Some(Recording {
            from: active.recorder.position().saturating_sub(lead),
        });
        self.shell.osd.show("録画開始");
    }

    pub(super) fn recording_seconds(&self) -> Option<u32> {
        let (recording, active) = (self.recording.as_ref()?, self.live.active.as_ref()?);
        let length = active.recorder.position().saturating_sub(recording.from);
        Some(u32::try_from(length.as_secs()).unwrap_or(u32::MAX))
    }

    pub(super) fn limit_recording(&mut self) {
        let full = self
            .recording_seconds()
            .is_some_and(|seconds| u64::from(seconds) >= Recording::LONGEST.as_secs());
        if full {
            self.stop_recording();
        }
    }

    pub(super) fn stop_recording(&mut self) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        self.windows.drop_hold();
        let Some(window) = self.live.active.as_ref().map(|active| active.window) else {
            return;
        };
        let path = self.reserve("mp4", window);
        let Some(active) = self.live.active.as_ref() else {
            return;
        };
        let end = active
            .recorder
            .position()
            .min(recording.from + Recording::LONGEST);
        let snapshot = active.recorder.clips(recording.from, end);
        let window = active.window;
        self.saving_started(CaptureKind::Recording);
        self.write_video(snapshot, window, path, Outcome::Recording);
    }
}
