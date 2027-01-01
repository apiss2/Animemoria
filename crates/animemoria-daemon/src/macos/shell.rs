use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{Sender, channel};

use animemoria_core::Action;
use animemoria_daemon::{Clipboard, Cue, Files, Notifier, Osd, Shortcuts, Tray, TrayMenu};
use arboard::ImageData;

use super::banner::Notice;
use super::host::{UiCommand, View};

#[derive(Clone)]
pub struct HostProxy(pub Sender<UiCommand>);

impl HostProxy {
    fn cue(&self, cue: Cue) {
        self.0.send(UiCommand::Show(View::Osd(cue))).ok();
    }
}

impl Osd for HostProxy {
    fn show(&self, text: &str) {
        self.cue(Cue::Show(text.to_owned()));
    }

    fn busy(&self, text: &str) {
        self.cue(Cue::Busy(text.to_owned()));
    }

    fn hide(&self) {
        self.cue(Cue::Hide);
    }
}

impl Tray for HostProxy {
    fn show(&self, menu: &TrayMenu) {
        self.0.send(UiCommand::Show(View::Menu(menu.clone()))).ok();
    }
}

impl Files for HostProxy {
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

impl Notifier for HostProxy {
    fn notify(&self, title: &str, body: &str, capture: Option<i64>) {
        let notice = Notice {
            title: title.to_owned(),
            body: body.to_owned(),
            capture,
        };
        self.0.send(UiCommand::Show(View::Notice(notice))).ok();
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
