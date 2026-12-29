use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub settings: PathBuf,
    pub history: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
    pub pictures: PathBuf,
}

impl Layout {
    pub fn new(config: &Path, data: &Path, pictures: &Path) -> Self {
        Self {
            settings: config.join("settings.toml"),
            history: data.join("history.db"),
            cache: data.join("cache"),
            logs: data.join("logs"),
            pictures: pictures.to_owned(),
        }
    }

    pub fn create(&self) -> std::io::Result<()> {
        let parents = [&self.settings, &self.history]
            .into_iter()
            .filter_map(|file| file.parent());
        for directory in parents.chain([self.cache.as_path(), self.logs.as_path()]) {
            std::fs::create_dir_all(directory)?;
        }
        Ok(())
    }
}

pub fn resolve_ffmpeg(
    program_directory: &Path,
    executable: &str,
    configured: Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let bundled = program_directory.join(executable);
    if exists(&bundled) {
        return bundled;
    }
    configured.unwrap_or_else(|| executable.into())
}

pub fn capture_path(
    root: &Path,
    time: DateTime<Local>,
    extension: &str,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let directory = root.join(time.format("%Y-%m-%d").to_string());
    let stem = time.format("%H%M%S-%3f").to_string();
    let mut path = directory.join(format!("{stem}.{extension}"));
    let mut number = 1;
    while exists(&path) {
        number += 1;
        path = directory.join(format!("{stem}-{number}.{extension}"));
    }
    path
}
