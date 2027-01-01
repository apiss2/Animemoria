mod overlay;
mod paths;
mod region;
mod registration;
mod resident;
mod server;
mod shell;
mod startup;
mod telemetry;
#[cfg(test)]
mod tests;
mod tray;

pub use overlay::{Card, Cue, Overlay};
pub use paths::Layout;
pub use registration::Browser;
pub use resident::{Event, Flow, Input, Platform, Resident, Setup, run};
pub use server::serve;
pub use shell::{
    Clipboard, Files, MediaSession, MediaSessions, Notifier, Osd, Shell, Shortcuts, Tray, Ui,
    UiProcess, shortcut_conflict,
};
pub use startup::{Command, InvalidArguments, Startup, command, delete_telemetry, prepare};
pub use telemetry::{Sent, Telemetry, TelemetryError};
pub use tray::{Recent, TrayItem, TrayMenu, TrayPicture};
