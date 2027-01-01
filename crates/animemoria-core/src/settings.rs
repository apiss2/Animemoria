use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::telemetry::is_telemetry_endpoint;

const PRIMARY: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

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
    #[error("telemetry_endpoint is not an accepted address")]
    Endpoint,
    #[error("shortcut {0} is assigned twice")]
    DuplicateShortcut(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectSetting {
    Auto,
    Wide,
    Standard,
    Uncropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditMode {
    Later,
    Immediately,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    Light,
    #[default]
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Screenshot,
    SaveReplay,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub save_root: PathBuf,
    pub delay_seconds: f64,
    pub replay_seconds: u32,
    pub record_lead_seconds: u32,
    pub candidate_seconds: f64,
    pub delete_source_on_save: bool,
    pub bitrate_mbps: u32,
    pub aspect: AspectSetting,
    pub edit_mode: EditMode,
    pub theme: Appearance,
    pub telemetry_enabled: bool,
    pub telemetry_endpoint: Option<String>,
    pub shortcuts: BTreeMap<Action, String>,
}

impl Default for Settings {
    fn default() -> Self {
        let shortcuts = [
            (Action::Screenshot, format!("{PRIMARY}+Shift+S")),
            (Action::SaveReplay, format!("{PRIMARY}+Shift+R")),
        ]
        .into_iter()
        .collect();
        Self {
            save_root: PathBuf::from("Animemoria"),
            delay_seconds: 0.15,
            replay_seconds: 15,
            record_lead_seconds: 0,
            candidate_seconds: 1.0,
            delete_source_on_save: true,
            bitrate_mbps: 16,
            aspect: AspectSetting::Auto,
            edit_mode: EditMode::Later,
            theme: Appearance::Dark,
            telemetry_enabled: true,
            telemetry_endpoint: None,
            shortcuts,
        }
    }
}

impl Settings {
    const MAX_DELAY_SECONDS: f64 = 0.5;
    const REPLAY_SECONDS: std::ops::RangeInclusive<u32> = 5..=60;
    const RECORD_LEAD_SECONDS: std::ops::RangeInclusive<u32> = 0..=10;
    pub const BITRATES_MBPS: [u32; 5] = [12, 16, 24, 36, 50];
    pub const CANDIDATE_SECONDS: [f64; 4] = [0.5, 1.0, 2.0, 3.0];

    pub fn candidate_window(&self) -> Duration {
        Duration::from_secs_f64(self.candidate_seconds)
    }

    pub fn frame_retention(&self) -> Duration {
        const SHORTEST: Duration = Duration::from_secs(1);
        let delay = Duration::from_secs_f64(self.delay_seconds);
        (self.candidate_window() * 2 + delay).max(SHORTEST)
    }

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
                (0.0..=Self::MAX_DELAY_SECONDS).contains(&self.delay_seconds),
            ),
            (
                "replay_seconds",
                Self::REPLAY_SECONDS.contains(&self.replay_seconds),
            ),
            (
                "record_lead_seconds",
                Self::RECORD_LEAD_SECONDS.contains(&self.record_lead_seconds),
            ),
            (
                "candidate_seconds",
                Self::CANDIDATE_SECONDS.contains(&self.candidate_seconds),
            ),
            (
                "bitrate_mbps",
                Self::BITRATES_MBPS.contains(&self.bitrate_mbps),
            ),
        ];
        if let Some((name, _)) = checks.into_iter().find(|(_, valid)| !valid) {
            return Err(SettingsError::OutOfRange(name));
        }
        let endpoint = self.telemetry_endpoint.as_deref();
        if endpoint.is_some_and(|url| !is_telemetry_endpoint(url)) {
            return Err(SettingsError::Endpoint);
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
