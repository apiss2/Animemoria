use std::path::Path;

use animemoria_core::{Capture, CaptureKind};
use animemoria_ipc::{CaptureSummary, Message, Tools};

use crate::Recent;

use super::Resident;

impl Resident {
    pub(super) fn list_recent(&mut self) {
        const IN_TRAY: usize = 8;
        let root = self.save_root();
        match self.history.recent(IN_TRAY) {
            Ok(captures) => {
                self.menu.shown.recent = captures
                    .into_iter()
                    .map(|capture| recent(&capture, &root))
                    .collect();
                self.menu.published = false;
            }
            Err(error) => self.report("履歴を読めません", &error.to_string()),
        }
    }

    pub(super) fn captures(&self) -> Result<Message, String> {
        const LISTED: usize = 200;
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
        source: Option<i64>,
    ) -> Result<Message, String> {
        let kind = CaptureKind::named(kind).ok_or("unknown kind of capture")?;
        if let Some(source) = source
            && let Some(found) = self.history.get(source).map_err(|e| e.to_string())?
        {
            self.reserved.insert(path.to_owned(), found.viewing);
        }
        self.record(kind, path).ok_or("history cannot be written")?;
        Ok(Message::Accepted)
    }

    pub(super) fn delete_capture(&mut self, id: i64) -> Result<Message, String> {
        let cached = self.history.delete(id).map_err(|e| e.to_string())?;
        self.discard(cached.into_iter().collect());
        self.list_recent();
        Ok(Message::Accepted)
    }

    pub(super) fn tools(&self) -> Message {
        Message::Tools(Tools {
            ffmpeg: self.ffmpeg.clone(),
            encoder: self.encoder.name().to_owned(),
            bitrate_mbps: self.settings.bitrate_mbps,
        })
    }
}

fn recent(capture: &Capture, root: &Path) -> Recent {
    let shown = capture
        .saved_path
        .strip_prefix(root)
        .ok()
        .or_else(|| capture.saved_path.file_name().map(Path::new))
        .unwrap_or(&capture.saved_path);
    Recent {
        capture: capture.id,
        label: shown.display().to_string(),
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
