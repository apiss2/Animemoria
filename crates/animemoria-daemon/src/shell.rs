use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;

use animemoria_core::Action;
use animemoria_ipc::Screen;

use crate::TrayMenu;

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSession {
    pub title: String,
    pub artist: String,
    pub position: Option<Duration>,
    pub playing: bool,
}

pub trait MediaSessions: Send {
    fn sessions(&self) -> Vec<MediaSession>;
}

pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str, capture: Option<i64>);
}

pub trait Clipboard: Send + Sync {
    fn copy_image(&self, width: u32, height: u32, rgb: &[u8]) -> Result<(), String>;
}

pub trait Osd {
    fn show(&self, text: &str);
    fn busy(&self, text: &str);
    fn hide(&self);
}

pub trait Shortcuts {
    fn register(&self, shortcuts: &BTreeMap<Action, String>) -> Result<(), String>;
}

pub fn shortcut_conflict(wanted: &BTreeMap<Action, String>, failed: &[Action]) -> String {
    let taken: Vec<&str> = failed
        .iter()
        .filter_map(|action| wanted.get(action).map(String::as_str))
        .collect();
    format!("他のアプリが使用中です: {}", taken.join(", "))
}

pub trait Tray {
    fn show(&self, menu: &TrayMenu);
}

pub trait Files {
    fn open_folder(&self, folder: &Path) -> io::Result<()>;
}

pub trait Ui {
    fn open(&mut self, screen: &Screen) -> io::Result<()>;
    fn process_ids(&mut self) -> Vec<u32>;
}

pub struct Shell {
    pub notifier: Arc<dyn Notifier>,
    pub clipboard: Arc<dyn Clipboard>,
    pub osd: Box<dyn Osd + Send>,
    pub shortcuts: Box<dyn Shortcuts + Send>,
    pub tray: Box<dyn Tray + Send>,
    pub files: Box<dyn Files + Send>,
    pub ui: Box<dyn Ui + Send>,
}

pub struct UiProcess {
    program: PathBuf,
    settings: Option<Child>,
    editors: Vec<Child>,
}

impl UiProcess {
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            settings: None,
            editors: Vec::new(),
        }
    }

    fn reap(&mut self) {
        self.settings = self
            .settings
            .take()
            .and_then(|mut child| running(&mut child).then_some(child));
        self.editors.retain_mut(running);
    }
}

fn running(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

impl Ui for UiProcess {
    fn open(&mut self, screen: &Screen) -> io::Result<()> {
        self.reap();
        if *screen == Screen::Settings && self.settings.is_some() {
            return Ok(());
        }
        let child = Command::new(&self.program)
            .args(screen.arguments())
            .spawn()?;
        if *screen == Screen::Settings {
            self.settings = Some(child);
        } else {
            self.editors.push(child);
        }
        Ok(())
    }

    fn process_ids(&mut self) -> Vec<u32> {
        self.reap();
        self.settings
            .iter()
            .chain(&self.editors)
            .map(Child::id)
            .collect()
    }
}
