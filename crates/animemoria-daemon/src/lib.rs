mod paths;
mod region;
mod registration;
mod resident;
mod server;
mod shell;
mod startup;
#[cfg(test)]
mod tests;
mod tray;

pub use paths::Layout;
pub use registration::Browser;
pub use resident::{Event, Flow, Input, Platform, Resident, Setup, run};
pub use server::serve;
pub use shell::{
    Clipboard, Files, MediaSession, MediaSessions, Notifier, Osd, Shell, Shortcuts, Tray, Ui,
    UiProcess, shortcut_conflict,
};
pub use startup::{InvalidArguments, Startup, home_argument, prepare};
pub use tray::{Recent, TrayItem, TrayMenu};
