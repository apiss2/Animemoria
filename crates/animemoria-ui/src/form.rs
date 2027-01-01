use std::collections::BTreeMap;
use std::path::PathBuf;

use animemoria_core::{Action, Appearance, AspectSetting, EditMode, Settings, SettingsError};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FormError {
    #[error("保存先が空です")]
    EmptyFolder,
    #[error("{0}のキーが空です")]
    EmptyShortcut(&'static str),
    #[error("ショートカット {0} が重複しています")]
    DuplicateShortcut(String),
    #[error("値が範囲外です: {0}")]
    OutOfRange(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub save_root: String,
    pub replay_seconds: f32,
    pub bitrate_mbps: u32,
    pub candidate_seconds: f64,
    pub delete_source_on_save: bool,
    pub aspect: AspectSetting,
    pub edit_immediately: bool,
    pub theme: Appearance,
    pub telemetry_enabled: bool,
    pub shortcuts: BTreeMap<Action, String>,
}

impl Form {
    pub const SHORTCUTS: [(Action, &'static str); 2] = [
        (Action::Screenshot, "スクリーンショット"),
        (Action::SaveReplay, "リプレイ保存"),
    ];

    pub const ASPECTS: [(AspectSetting, &'static str); 4] = [
        (AspectSetting::Auto, "自動"),
        (AspectSetting::Wide, "16:9"),
        (AspectSetting::Standard, "4:3"),
        (AspectSetting::Uncropped, "切り出しなし"),
    ];

    pub const APPEARANCES: [(Appearance, &'static str); 2] =
        [(Appearance::Light, "ライト"), (Appearance::Dark, "ダーク")];

    pub fn new(settings: &Settings) -> Self {
        Self {
            save_root: settings.save_root.to_string_lossy().into_owned(),
            replay_seconds: settings.replay_seconds as f32,
            bitrate_mbps: settings.bitrate_mbps,
            candidate_seconds: settings.candidate_seconds,
            delete_source_on_save: settings.delete_source_on_save,
            aspect: settings.aspect,
            edit_immediately: settings.edit_mode == EditMode::Immediately,
            theme: settings.theme,
            telemetry_enabled: settings.telemetry_enabled,
            shortcuts: settings.shortcuts.clone(),
        }
    }

    pub fn apply(&self, current: &Settings) -> Result<Settings, FormError> {
        let folder = self.save_root.trim();
        if folder.is_empty() {
            return Err(FormError::EmptyFolder);
        }
        let mut shortcuts = current.shortcuts.clone();
        for (action, label) in Self::SHORTCUTS {
            let keys = self.shortcuts.get(&action).map_or("", |keys| keys.trim());
            if keys.is_empty() {
                return Err(FormError::EmptyShortcut(label));
            }
            shortcuts.insert(action, keys.to_owned());
        }
        let edit_mode = if self.edit_immediately {
            EditMode::Immediately
        } else {
            EditMode::Later
        };
        let settings = Settings {
            save_root: PathBuf::from(folder),
            replay_seconds: self.replay_seconds.round() as u32,
            bitrate_mbps: self.bitrate_mbps,
            candidate_seconds: self.candidate_seconds,
            delete_source_on_save: self.delete_source_on_save,
            aspect: self.aspect,
            edit_mode,
            theme: self.theme,
            telemetry_enabled: self.telemetry_enabled,
            shortcuts,
            ..current.clone()
        };
        match settings.to_toml() {
            Ok(_) => Ok(settings),
            Err(SettingsError::DuplicateShortcut(keys)) => Err(FormError::DuplicateShortcut(keys)),
            Err(SettingsError::OutOfRange(name)) => Err(FormError::OutOfRange(name)),
            Err(_) => Err(FormError::OutOfRange("settings")),
        }
    }
}
