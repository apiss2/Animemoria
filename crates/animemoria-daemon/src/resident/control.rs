use std::collections::BTreeMap;

use animemoria_core::{ReplayState, Settings};
use animemoria_ipc::{Message, ResidentState, Screen};
use animemoria_media::Recorder;

use super::Resident;

impl Resident {
    pub(super) fn answer(&mut self, request: Message) -> Message {
        let outcome = match request {
            Message::GetState => return Message::State(self.state()),
            Message::GetTools => return self.tools(),
            Message::GetCaptures => self.captures(),
            Message::GetCapture { id } => self.capture(id),
            Message::AddCapture { kind, path, source } => self.add_capture(&kind, &path, source),
            Message::DeleteCapture { id } => self.delete_capture(id),
            Message::GetSettings => self.settings.to_toml().map_or_else(
                |error| Err(error.to_string()),
                |toml| Ok(Message::CurrentSettings { toml }),
            ),
            Message::UpdateSettings { toml } => self.update(&toml).map(|()| Message::Accepted),
            Message::HoldShortcuts { held } => {
                self.suspend_shortcuts(held).map(|()| Message::Accepted)
            }
            Message::SettingsChanged => self.reload().map(|()| Message::Accepted),
            Message::ShowEditor { capture } => {
                match capture {
                    Some(id) => self.open_capture_screen(id),
                    None => self.open_ui(&Screen::Settings),
                }
                Ok(Message::Accepted)
            }
            Message::Playback(report) => {
                self.played(report);
                Ok(Message::Accepted)
            }
            _ => Err("unexpected message".to_owned()),
        };
        outcome.unwrap_or_else(|reason| Message::Rejected { reason })
    }

    fn state(&self) -> ResidentState {
        ResidentState {
            replaying: matches!(self.replay.state(), ReplayState::Running { .. }),
            recording_seconds: self.recording_seconds(),
            problem: self.problem.clone(),
        }
    }

    fn update(&mut self, toml: &str) -> Result<(), String> {
        let next = Settings::from_toml(toml).map_err(|e| e.to_string())?;
        self.register(&next)?;
        next.save(&self.layout.settings)
            .map_err(|e| e.to_string())?;
        self.adopt(next);
        Ok(())
    }

    fn reload(&mut self) -> Result<(), String> {
        let next = Settings::load(&self.layout.settings).map_err(|e| e.to_string())?;
        self.register(&next)?;
        self.adopt(next);
        Ok(())
    }

    fn suspend_shortcuts(&mut self, held: bool) -> Result<(), String> {
        let wanted = if held {
            BTreeMap::new()
        } else {
            self.settings.shortcuts.clone()
        };
        self.shell.shortcuts.register(&wanted)
    }

    fn register(&mut self, next: &Settings) -> Result<(), String> {
        if next.shortcuts == self.settings.shortcuts {
            return Ok(());
        }
        self.shell.shortcuts.register(&next.shortcuts)?;
        self.problem = None;
        Ok(())
    }

    fn adopt(&mut self, next: Settings) {
        let encoding = |s: &Settings| s.bitrate_mbps;
        let changed = encoding(&next) != encoding(&self.settings);
        if changed {
            self.record_with(Recorder::seal);
            self.stop_recording();
        }
        self.settings = next;
        self.live.frames.retain(self.settings.frame_retention());
        self.list_recent();
        if changed && self.live.active.is_some() {
            let recorder = self.recorder();
            if let Some(active) = self.live.active.as_mut() {
                active.recorder = recorder;
            }
        }
    }
}
