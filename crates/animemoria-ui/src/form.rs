use std::collections::BTreeMap;
use std::path::PathBuf;

use animemoria_core::{Action, AspectSetting, EditMode, Settings, SettingsError};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FormError {
    #[error("保存先を入力してください")]
    EmptyFolder,
    #[error("{0}のショートカットを入力してください")]
    EmptyShortcut(&'static str),
    #[error("ショートカット {0} が重複しています")]
    DuplicateShortcut(String),
    #[error("値が範囲外です: {0}")]
    OutOfRange(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub save_root: String,
    pub delay_seconds: f32,
    pub replay_seconds: f32,
    pub record_lead_seconds: f32,
    pub bitrate_mbps: f32,
    pub aspect: AspectSetting,
    pub copy_to_clipboard: bool,
    pub edit_immediately: bool,
    pub shortcuts: BTreeMap<Action, String>,
}

impl Form {
    pub const SHORTCUTS: [(Action, &'static str); 8] = [
        (Action::Screenshot, "スクリーンショット"),
        (Action::SaveReplay, "リプレイ保存"),
        (Action::ToggleRecording, "録画の開始・停止"),
        (Action::SaveReplayAsGif, "リプレイをGIF保存"),
        (Action::CycleAspect, "比率の切替"),
        (Action::Bookmark, "シーンブックマーク"),
        (Action::LockWindow, "対象ウィンドウのロック"),
        (Action::OpenEditor, "編集画面を開く"),
    ];

    pub const ASPECTS: [(AspectSetting, &'static str); 4] = [
        (AspectSetting::Auto, "自動"),
        (AspectSetting::Wide, "16:9"),
        (AspectSetting::Standard, "4:3"),
        (AspectSetting::Uncropped, "切り出しなし"),
    ];

    pub fn new(settings: &Settings) -> Self {
        Self {
            save_root: settings.save_root.to_string_lossy().into_owned(),
            delay_seconds: settings.delay_seconds as f32,
            replay_seconds: settings.replay_seconds as f32,
            record_lead_seconds: settings.record_lead_seconds as f32,
            bitrate_mbps: settings.bitrate_mbps as f32,
            aspect: settings.aspect,
            copy_to_clipboard: settings.copy_to_clipboard,
            edit_immediately: settings.edit_mode == EditMode::Immediately,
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
            delay_seconds: (f64::from(self.delay_seconds) * 100.0).round() / 100.0,
            replay_seconds: self.replay_seconds.round() as u32,
            record_lead_seconds: self.record_lead_seconds.round() as u32,
            bitrate_mbps: self.bitrate_mbps.round() as u32,
            aspect: self.aspect,
            copy_to_clipboard: self.copy_to_clipboard,
            edit_mode,
            introduced: current.introduced,
            shortcuts,
        };
        match settings.to_toml() {
            Ok(_) => Ok(settings),
            Err(SettingsError::DuplicateShortcut(keys)) => Err(FormError::DuplicateShortcut(keys)),
            Err(SettingsError::OutOfRange(name)) => Err(FormError::OutOfRange(name)),
            Err(_) => Err(FormError::OutOfRange("settings")),
        }
    }
}
