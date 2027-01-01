use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use animemoria_core::{Episode, Viewing, folder_name};
use chrono::{DateTime, Local};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub settings: PathBuf,
    pub history: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
    pub telemetry_key: PathBuf,
    pub pictures: PathBuf,
}

impl Layout {
    pub fn new(config: &Path, data: &Path, pictures: &Path) -> Self {
        Self {
            settings: config.join("settings.toml"),
            history: data.join("history.db"),
            cache: data.join("cache"),
            logs: data.join("logs"),
            telemetry_key: data.join("telemetry.key"),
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
    searched: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let bundled = program_directory.join(executable);
    if exists(&bundled) {
        return bundled;
    }
    configured
        .or_else(|| {
            searched
                .iter()
                .map(|directory| directory.join(executable))
                .find(|candidate| exists(candidate))
        })
        .unwrap_or_else(|| executable.into())
}

pub fn ffmpeg_directories(path: Option<&OsStr>) -> Vec<PathBuf> {
    const HOMEBREW: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
    path.into_iter()
        .flat_map(std::env::split_paths)
        .chain(HOMEBREW.map(PathBuf::from))
        .collect()
}

pub fn capture_path(
    root: &Path,
    viewing: &Viewing,
    time: DateTime<Local>,
    extension: &str,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let work = viewing.work.as_ref();
    let directory = work.and_then(|work| folder_name(&work.title)).map_or_else(
        || root.join(time.format("%Y-%m-%d").to_string()),
        |title| root.join(title),
    );
    let parts = [
        work.and_then(|work| work.episode.as_ref())
            .and_then(episode_name),
        viewing.position_seconds.and_then(position_name),
        Some(time.format("%Y%m%d-%H%M%S").to_string()),
    ];
    let stem = parts.into_iter().flatten().collect::<Vec<_>>().join("_");
    let mut path = directory.join(format!("{stem}.{extension}"));
    let mut number = 1;
    while exists(&path) {
        number += 1;
        path = directory.join(format!("{stem}-{number}.{extension}"));
    }
    path
}

fn episode_name(episode: &Episode) -> Option<String> {
    match episode {
        Episode::Number(number) => Some(format!("第{number:02}話")),
        Episode::Special(name) => folder_name(name),
    }
}

fn position_name(seconds: f64) -> Option<String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let total = seconds as u64;
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    Some(if hours > 0 {
        format!("{hours}h{minutes:02}m{seconds:02}s")
    } else {
        format!("{minutes:02}m{seconds:02}s")
    })
}
