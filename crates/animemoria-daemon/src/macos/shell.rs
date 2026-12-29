use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use animemoria_core::Action;
use animemoria_daemon::{Clipboard, Files, Notifier, Osd, Shortcuts, Tray, TrayMenu};
use arboard::ImageData;

use super::host::UiCommand;

const NOTIFICATION: [&str; 6] = [
    "-e",
    "on run argv",
    "-e",
    "display notification (item 2 of argv) with title (item 1 of argv)",
    "-e",
    "end run",
];

#[derive(Clone)]
pub struct HostProxy(pub Sender<UiCommand>);

impl Osd for HostProxy {
    fn show(&self, text: &str) {
        self.0.send(UiCommand::Osd(text.to_owned())).ok();
    }
}

impl Tray for HostProxy {
    fn show(&self, menu: &TrayMenu) {
        self.0.send(UiCommand::Menu(menu.clone())).ok();
    }
}

impl Files for HostProxy {
    fn choose(&self, chosen: Box<dyn FnOnce(PathBuf) + Send>) {
        self.0.send(UiCommand::Choose(chosen)).ok();
    }

    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        let status = Command::new("open").arg(folder).status()?;
        if status.success() {
            return Ok(());
        }
        Err(io::Error::other(format!("open failed: {status}")))
    }
}

impl Shortcuts for HostProxy {
    fn register(&self, shortcuts: &BTreeMap<Action, String>) -> Result<(), String> {
        let (reply, answer) = channel();
        let gone = |_| "resident UI is not running".to_owned();
        self.0
            .send(UiCommand::Register(shortcuts.clone(), reply))
            .map_err(|e| gone(e.to_string()))?;
        answer.recv().map_err(|e| gone(e.to_string()))?
    }
}

pub struct ScriptNotifier;

impl Notifier for ScriptNotifier {
    fn notify(&self, title: &str, body: &str) {
        let mut command = Command::new("osascript");
        command.args(NOTIFICATION).args([title, body]);
        thread::spawn(move || match command.status() {
            Ok(status) if status.success() => {}
            outcome => tracing::warn!(?outcome, "notification was not shown"),
        });
    }
}

pub struct MacClipboard;

impl Clipboard for MacClipboard {
    fn copy_image(&self, width: u32, height: u32, rgb: &[u8]) -> Result<(), String> {
        let rgba: Vec<u8> = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
        let image = ImageData {
            width: width as usize,
            height: height as usize,
            bytes: Cow::Owned(rgba),
        };
        arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_image(image))
            .map_err(|error| error.to_string())
    }
}
