use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    ShowEditor { capture: Option<i64> },
    SettingsChanged,
    GetSettings,
    CurrentSettings { toml: String },
    UpdateSettings { toml: String },
    GetState,
    State(ResidentState),
    Playback(PlaybackReport),
    Accepted,
    Rejected { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentState {
    pub replaying: bool,
    pub recording_seconds: Option<u32>,
    pub locked_window: Option<String>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackReport {
    pub window_title: String,
    pub playing: bool,
    pub position_seconds: Option<f64>,
    pub video: Option<VideoBox>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VideoBox {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub inner_width: f64,
    pub inner_height: f64,
    pub device_pixel_ratio: f64,
    pub video_width: u32,
    pub video_height: u32,
}
