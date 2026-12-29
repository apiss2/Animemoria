use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use animemoria_daemon::Files;

const EDITABLE: [&str; 8] = ["png", "jpg", "jpeg", "mp4", "mkv", "webm", "mov", "gif"];

pub struct WindowsFiles;

impl Files for WindowsFiles {
    fn choose(&self, chosen: Box<dyn FnOnce(PathBuf) + Send>) {
        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .add_filter("画像・動画", &EDITABLE)
                .pick_file();
            if let Some(path) = picked {
                chosen(path);
            }
        });
    }

    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        Command::new("explorer").arg(folder).spawn().map(drop)
    }
}
