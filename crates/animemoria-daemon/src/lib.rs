mod cache;
mod paths;
mod region;
mod resident;
mod server;
mod shell;
mod startup;
mod target;

pub use paths::{Layout, capture_path, resolve_ffmpeg};
pub use region::{crop_ratio, region};
pub use resident::{Event, Flow, Input, Platform, Resident, Setup, run};
pub use server::{serve, show_running_instance};
pub use shell::{Clipboard, Notifier, Osd, Shell, Shortcuts, Tray, Ui, UiProcess};
pub use startup::{Startup, prepare};
pub use target::choose_target;
