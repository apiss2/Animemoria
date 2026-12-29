use std::collections::BTreeMap;

use animemoria_core::{Action, AspectSetting, Playback, ReplayState, Settings};
use animemoria_ipc::{Message, PlaybackReport, ResidentState};

use super::Resident;

const SUPPORTED: [Action; 7] = [
    Action::Screenshot,
    Action::SaveReplay,
    Action::ToggleRecording,
    Action::SaveReplayAsGif,
    Action::CycleAspect,
    Action::LockWindow,
    Action::OpenEditor,
];

impl Resident {
    pub(super) fn supported(&self) -> BTreeMap<Action, String> {
        supported(&self.settings)
    }

    pub(super) fn cycle_aspect(&mut self) {
        let (next, label) = match self.settings.aspect {
            AspectSetting::Auto => (AspectSetting::Wide, "16:9"),
            AspectSetting::Wide => (AspectSetting::Standard, "4:3"),
            AspectSetting::Standard => (AspectSetting::Uncropped, "切り出しなし"),
            AspectSetting::Free | AspectSetting::Uncropped => (AspectSetting::Auto, "自動"),
        };
        self.settings.aspect = next;
        self.shell.osd.show(&format!("比率: {label}"));
        if let Err(error) = self.settings.save(&self.layout.settings) {
            self.report("設定を保存できません", &error.to_string());
        }
    }

    pub(super) fn toggle_lock(&mut self, candidate: Option<u64>) {
        if let Err(error) = self.refresh_windows() {
            return self.report("ウィンドウを調べられません", &error.to_string());
        }
        let now = self.platform.desktop.now().unwrap_or_default();
        self.locked = match self.locked {
            Some(_) => None,
            None => candidate.or_else(|| self.focused()).or(self.target(now)),
        };
        let text = self
            .locked
            .and_then(|id| self.title(id))
            .map_or("ロック解除".to_owned(), |title| {
                format!("ロック: {title}")
            });
        self.shell.osd.show(&text);
    }

    pub(super) fn answer(&mut self, request: Message) -> Message {
        let outcome = match request {
            Message::GetState => return Message::State(self.state()),
            Message::GetTools => return self.tools(),
            Message::GetCaptures => self.captures(),
            Message::GetCapture { id } => self.capture(id),
            Message::AddCapture { kind, path } => self.add_capture(&kind, &path),
            Message::GetSettings => self.settings.to_toml().map_or_else(
                |error| Err(error.to_string()),
                |toml| Ok(Message::CurrentSettings { toml }),
            ),
            Message::UpdateSettings { toml } => self.update(&toml).map(|()| Message::Accepted),
            Message::SettingsChanged => self.reload().map(|()| Message::Accepted),
            Message::ShowEditor { capture } => {
                self.open_ui(capture);
                Ok(Message::Accepted)
            }
            Message::Playback(report) => {
                self.played(&report);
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
            locked_window: self.locked.and_then(|id| self.title(id)),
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

    fn register(&mut self, next: &Settings) -> Result<(), String> {
        let wanted = supported(next);
        if wanted == self.supported() {
            return Ok(());
        }
        self.shell.shortcuts.register(&wanted)?;
        self.problem = None;
        Ok(())
    }

    fn adopt(&mut self, next: Settings) {
        let encoding = |s: &Settings| s.bitrate_mbps;
        let changed = encoding(&next) != encoding(&self.settings);
        if changed {
            self.stop_recording();
        }
        self.settings = next;
        if changed && self.active.is_some() {
            let recorder = self.recorder();
            if let Some(active) = self.active.as_mut() {
                active.recorder = recorder;
            }
        }
    }

    fn played(&mut self, report: &PlaybackReport) {
        let now = self.platform.desktop.now().unwrap_or_default();
        let playback = if report.playing {
            Playback::Playing
        } else {
            Playback::StoppedAt(now)
        };
        let found = self
            .windows
            .iter()
            .find(|w| w.title.contains(&report.window_title));
        if let Some(window) = found {
            self.playback.insert(window.id, playback);
        }
    }
}

fn supported(settings: &Settings) -> BTreeMap<Action, String> {
    settings
        .shortcuts
        .iter()
        .filter(|(action, _)| SUPPORTED.contains(action))
        .map(|(action, keys)| (*action, keys.clone()))
        .collect()
}
