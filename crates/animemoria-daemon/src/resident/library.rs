use animemoria_core::{Capture, CaptureKind};
use animemoria_ipc::{CaptureSummary, Message, Tools};

use super::Resident;

const LISTED: usize = 200;

impl Resident {
    pub(super) fn captures(&self) -> Result<Message, String> {
        let captures = self.history.recent(LISTED).map_err(|e| e.to_string())?;
        Ok(Message::Captures {
            captures: captures.into_iter().map(summary).collect(),
        })
    }

    pub(super) fn capture(&self, id: i64) -> Result<Message, String> {
        self.history.use_candidates(id).map_err(|e| e.to_string())?;
        let found = self.history.get(id).map_err(|e| e.to_string())?;
        found.map_or_else(
            || Err("capture is not in the history".to_owned()),
            |found| {
                Ok(Message::CaptureFound {
                    capture: summary(found),
                })
            },
        )
    }

    pub(super) fn add_capture(
        &mut self,
        kind: &str,
        path: &std::path::Path,
    ) -> Result<Message, String> {
        let kind = CaptureKind::named(kind).ok_or("unknown kind of capture")?;
        self.record(kind, path).ok_or("history cannot be written")?;
        Ok(Message::Accepted)
    }

    pub(super) fn tools(&self) -> Message {
        Message::Tools(Tools {
            ffmpeg: self.ffmpeg.clone(),
            encoder: self.encoder.name().to_owned(),
            save_root: self.save_root(),
            bitrate_mbps: self.settings.bitrate_mbps,
        })
    }
}

fn summary(capture: Capture) -> CaptureSummary {
    CaptureSummary {
        id: capture.id,
        kind: capture.kind.name().to_owned(),
        path: capture.saved_path,
        created_unix_ms: capture.created_unix_ms,
        candidates: capture.candidates,
    }
}
