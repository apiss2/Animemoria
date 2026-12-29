use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Arc;

use animemoria_core::Action;

pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

pub trait Clipboard: Send + Sync {
    fn copy_image(&self, width: u32, height: u32, rgb: &[u8]) -> Result<(), String>;
}

pub trait Osd {
    fn show(&self, text: &str);
}

pub trait Shortcuts {
    fn register(&self, shortcuts: &BTreeMap<Action, String>) -> Result<(), String>;
}

pub trait Tray {
    fn status(&self, text: &str);
}

pub trait Ui {
    fn open(&mut self, capture: Option<i64>) -> io::Result<()>;
    fn process_id(&self) -> Option<u32>;
}

pub struct Shell {
    pub notifier: Arc<dyn Notifier>,
    pub clipboard: Arc<dyn Clipboard>,
    pub osd: Box<dyn Osd + Send>,
    pub shortcuts: Box<dyn Shortcuts + Send>,
    pub tray: Box<dyn Tray + Send>,
    pub ui: Box<dyn Ui + Send>,
}

pub struct UiProcess {
    program: PathBuf,
    child: Option<Child>,
}

impl UiProcess {
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            child: None,
        }
    }

    fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
}

impl Ui for UiProcess {
    fn open(&mut self, capture: Option<i64>) -> io::Result<()> {
        if capture.is_none() && self.running() {
            return Ok(());
        }
        let mut command = Command::new(&self.program);
        if let Some(capture) = capture {
            command.args(["--capture", &capture.to_string()]);
        }
        self.child = Some(command.spawn()?);
        Ok(())
    }

    fn process_id(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }
}
