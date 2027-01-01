use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    ShowEditor {
        capture: Option<i64>,
    },
    SettingsChanged,
    GetSettings,
    CurrentSettings {
        toml: String,
    },
    UpdateSettings {
        toml: String,
    },
    HoldShortcuts {
        held: bool,
    },
    GetState,
    GetCaptures,
    Captures {
        captures: Vec<CaptureSummary>,
    },
    GetCapture {
        id: i64,
    },
    CaptureFound {
        capture: CaptureSummary,
    },
    AddCapture {
        kind: String,
        path: PathBuf,
        source: Option<i64>,
    },
    DeleteCapture {
        id: i64,
    },
    GetTools,
    Tools(Tools),
    State(ResidentState),
    Playback(PlaybackReport),
    Accepted,
    Rejected {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSummary {
    pub id: i64,
    pub kind: String,
    pub path: PathBuf,
    pub created_unix_ms: i64,
    pub candidates: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub encoder: String,
    pub bitrate_mbps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentState {
    pub replaying: bool,
    pub recording_seconds: Option<u32>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackReport {
    pub window_title: String,
    pub playing: bool,
    pub position_seconds: Option<f64>,
    pub video: Option<VideoBox>,
    pub service: Option<String>,
    pub work_title: Option<String>,
    pub episode: Option<String>,
    pub confidence: Option<f64>,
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
