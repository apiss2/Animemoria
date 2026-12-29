use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_DELAY_SECONDS: f64 = 0.5;
const REPLAY_SECONDS: std::ops::RangeInclusive<u32> = 5..=60;
const RECORD_LEAD_SECONDS: std::ops::RangeInclusive<u32> = 0..=10;
const BITRATE_MBPS: std::ops::RangeInclusive<u32> = 12..=50;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("settings are not valid: {0}")]
    Syntax(#[from] toml::de::Error),
    #[error("settings cannot be written: {0}")]
    Unwritable(#[from] toml::ser::Error),
    #[error("{0} is out of range")]
    OutOfRange(&'static str),
    #[error("shortcut {0} is assigned twice")]
    DuplicateShortcut(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectSetting {
    Auto,
    Wide,
    Standard,
    Free,
    Uncropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditMode {
    Later,
    Immediately,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Screenshot,
    SaveReplay,
    ToggleRecording,
    SaveReplayAsGif,
    CycleAspect,
    Bookmark,
    LockWindow,
    OpenEditor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub save_root: PathBuf,
    pub delay_seconds: f64,
    pub replay_seconds: u32,
    pub record_lead_seconds: u32,
    pub bitrate_mbps: u32,
    pub aspect: AspectSetting,
    pub copy_to_clipboard: bool,
    pub edit_mode: EditMode,
    pub introduced: bool,
    pub shortcuts: BTreeMap<Action, String>,
}

impl Default for Settings {
    fn default() -> Self {
        let shortcuts = [
            (Action::Screenshot, "Ctrl+Shift+S"),
            (Action::SaveReplay, "Ctrl+Shift+R"),
            (Action::ToggleRecording, "Ctrl+Shift+V"),
            (Action::SaveReplayAsGif, "Ctrl+Shift+G"),
            (Action::CycleAspect, "Ctrl+Shift+A"),
            (Action::Bookmark, "Ctrl+Shift+B"),
            (Action::LockWindow, "Ctrl+Shift+L"),
            (Action::OpenEditor, "Ctrl+Shift+E"),
        ]
        .into_iter()
        .map(|(action, keys)| (action, keys.to_owned()))
        .collect();
        Self {
            save_root: PathBuf::from("Animemoria"),
            delay_seconds: 0.15,
            replay_seconds: 15,
            record_lead_seconds: 0,
            bitrate_mbps: 16,
            aspect: AspectSetting::Auto,
            copy_to_clipboard: true,
            edit_mode: EditMode::Later,
            introduced: false,
            shortcuts,
        }
    }
}

impl Settings {
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let settings: Self = toml::from_str(text)?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn to_toml(&self) -> Result<String, SettingsError> {
        self.validate()?;
        Ok(toml::to_string(self)?)
    }

    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        match fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        let text = self.to_toml()?;
        let staged = path.with_extension("toml.new");
        let mut file = fs::File::create(&staged)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(staged, path)?;
        Ok(())
    }

    fn validate(&self) -> Result<(), SettingsError> {
        let checks = [
            (
                "delay_seconds",
                (0.0..=MAX_DELAY_SECONDS).contains(&self.delay_seconds),
            ),
            (
                "replay_seconds",
                REPLAY_SECONDS.contains(&self.replay_seconds),
            ),
            (
                "record_lead_seconds",
                RECORD_LEAD_SECONDS.contains(&self.record_lead_seconds),
            ),
            ("bitrate_mbps", BITRATE_MBPS.contains(&self.bitrate_mbps)),
        ];
        if let Some((name, _)) = checks.into_iter().find(|(_, valid)| !valid) {
            return Err(SettingsError::OutOfRange(name));
        }
        let mut used = BTreeSet::new();
        match self
            .shortcuts
            .values()
            .find(|keys| !used.insert(keys.to_lowercase()))
        {
            Some(keys) => Err(SettingsError::DuplicateShortcut(keys.clone())),
            None => Ok(()),
        }
    }
}
