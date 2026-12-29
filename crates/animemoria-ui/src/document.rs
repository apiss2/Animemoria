use std::io;
use std::path::{Path, PathBuf};

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_media::MediaError;
use thiserror::Error;

use crate::{Still, Video};

const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];
const VIDEOS: [&str; 5] = ["mp4", "mkv", "webm", "mov", "gif"];

#[derive(Debug, Error)]
pub enum EditError {
    #[error("ファイルを扱えません: {0}")]
    Io(#[from] io::Error),
    #[error("映像を処理できません: {0}")]
    Media(#[from] MediaError),
    #[error("GIF を作れません: {0}")]
    Gif(#[from] animemoria_gif::GifError),
    #[error("対応していない形式です")]
    Unsupported,
    #[error("パンを合成できません: {0}")]
    Stitch(#[from] animemoria_stitch::StitchError),
    #[error("区間が長すぎます。短くしてください")]
    TooLong,
    #[error("自動合成に自信がありません。ずれを確認して「確定」を押してください")]
    Unconfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Video,
}

impl Kind {
    pub fn of(path: &Path) -> Result<Self, EditError> {
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            e if PICTURES.contains(&e) => Ok(Self::Picture),
            e if VIDEOS.contains(&e) => Ok(Self::Video),
            _ => Err(EditError::Unsupported),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Document {
    Still(Still),
    Video(Video),
}

pub fn open(
    tools: &Tools,
    path: &Path,
    capture: Option<&CaptureSummary>,
) -> Result<Document, EditError> {
    match Kind::of(path)? {
        Kind::Picture => {
            let candidates = capture.and_then(|c| c.candidates.as_deref());
            Still::open(tools, path, candidates).map(Document::Still)
        }
        Kind::Video => Video::open(tools, path).map(Document::Video),
    }
}

pub fn output_path(save_root: &Path, source: &Path, extension: &str) -> PathBuf {
    let stem = source
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let folder = save_root.join("edited");
    let mut path = folder.join(format!("{stem}-edit.{extension}"));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{stem}-edit-{number}.{extension}"));
        number += 1;
    }
    path
}
