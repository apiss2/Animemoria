use std::io;
use std::path::Path;
use std::process::Command;

use animemoria_daemon::Files;

pub struct WindowsFiles;

impl Files for WindowsFiles {
    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        Command::new("explorer").arg(folder).spawn().map(drop)
    }
}
