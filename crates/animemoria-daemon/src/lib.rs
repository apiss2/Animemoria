mod media;
mod paths;
mod region;
mod registration;
mod resident;
mod server;
mod shell;
mod startup;
mod target;
mod tray;

pub use media::{MediaSession, MediaSessions, timeline_position};
pub use paths::{Layout, capture_path, resolve_ffmpeg};
pub use region::{crop_ratio, region};
pub use registration::{Browser, HOST_NAME};
pub use resident::{Event, Flow, Input, Platform, Resident, Setup, run};
pub use server::{serve, show_running_instance};
pub use shell::{
    Clipboard, Files, Notifier, Osd, Shell, Shortcuts, Tray, Ui, UiProcess, shortcut_conflict,
};
pub use startup::{InvalidArguments, Startup, home_argument, prepare};
pub use target::choose_target;
pub use tray::{Recent, TrayItem, TrayMenu};
