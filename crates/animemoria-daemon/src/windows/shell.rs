use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{Sender, channel};

use animemoria_core::Action;
use animemoria_daemon::{
    Clipboard, Cue, Event, Files, Input, Notifier, Osd, Shortcuts, Tray, TrayMenu,
};
use arboard::ImageData;
use tauri_winrt_notification::Toast;
use winsafe as w;
use winsafe::co;

use super::host::UiCommand;

#[derive(Clone)]
pub struct HostProxy(pub Sender<UiCommand>);

impl Osd for HostProxy {
    fn show(&self, text: &str) {
        self.0.send(UiCommand::Osd(Cue::Show(text.to_owned()))).ok();
    }

    fn busy(&self, text: &str) {
        self.0.send(UiCommand::Osd(Cue::Busy(text.to_owned()))).ok();
    }

    fn hide(&self) {
        self.0.send(UiCommand::Osd(Cue::Hide)).ok();
    }
}

impl Tray for HostProxy {
    fn show(&self, menu: &TrayMenu) {
        self.0.send(UiCommand::Menu(menu.clone())).ok();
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

pub struct ToastNotifier(Sender<Event>);

impl ToastNotifier {
    const APPLICATION_ID: &str = "Animemoria.Daemon";

    pub fn register(events: Sender<Event>) -> Self {
        if let Err(error) = register_application() {
            tracing::warn!(%error, "notifications cannot be registered");
        }
        Self(events)
    }
}

fn register_application() -> w::SysResult<()> {
    let (key, _) = w::HKEY::CURRENT_USER.RegCreateKeyEx(
        &format!(
            "Software\\Classes\\AppUserModelId\\{}",
            ToastNotifier::APPLICATION_ID
        ),
        None,
        co::REG_OPTION::NON_VOLATILE,
        co::KEY::WRITE,
        None,
    )?;
    key.RegSetValueEx(
        Some("DisplayName"),
        w::RegistryValue::Sz("Animemoria".to_owned()),
    )
}

impl Notifier for ToastNotifier {
    fn notify(&self, title: &str, body: &str, capture: Option<i64>) {
        let mut toast = Toast::new(ToastNotifier::APPLICATION_ID)
            .title(title)
            .text1(body)
            .sound(None);
        if let Some(capture) = capture {
            let events = self.0.clone();
            toast = toast.on_activated(move |_| {
                events.send(Event::Input(Input::Open(capture))).ok();
                Ok(())
            });
        }
        if let Err(error) = toast.show() {
            tracing::warn!(%error, "notification was not shown");
        }
    }
}

pub struct WindowsClipboard;

impl Clipboard for WindowsClipboard {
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

pub struct WindowsFiles;

impl Files for WindowsFiles {
    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        Command::new("explorer").arg(folder).spawn().map(drop)
    }
}
