mod media;
mod paths;
mod region;
mod registration;
mod resident;
mod server;
mod shell;
mod startup;
mod target;

pub use media::{MediaSession, MediaSessions};
pub use paths::{Layout, capture_path, resolve_ffmpeg};
pub use region::{crop_ratio, region};
pub use registration::{Browser, HOST_NAME};
pub use resident::{Event, Flow, Input, Platform, Resident, Setup, run};
pub use server::{serve, show_running_instance};
pub use shell::{Clipboard, Notifier, Osd, Shell, Shortcuts, Tray, Ui, UiProcess};
pub use startup::{Startup, prepare};
pub use target::choose_target;
