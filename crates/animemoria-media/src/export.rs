use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ffmpeg;
use crate::{Clip, EncodeSettings, MediaError};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropRatio {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl CropRatio {
    fn filter(self) -> Result<String, MediaError> {
        let Self {
            x,
            y,
            width,
            height,
        } = self;
        let inside = x >= 0.0
            && y >= 0.0
            && width > 0.0
            && height > 0.0
            && x + width <= 1.0
            && y + height <= 1.0;
        if !inside {
            return Err(MediaError::InvalidCrop);
        }
        Ok(format!(
            "crop=trunc(iw*{width}/2)*2:trunc(ih*{height}/2)*2:iw*{x}:ih*{y}"
        ))
    }
}

pub fn export(
    settings: &EncodeSettings,
    clips: &[Clip],
    crop: Option<CropRatio>,
    output: &Path,
) -> Result<(), MediaError> {
    let Some(first) = clips.first() else {
        return Err(MediaError::EmptyClip);
    };
    let crop = crop.map(CropRatio::filter).transpose()?;
    let parts = Parts::write(clips, output)?;
    let size = (first.info.width, first.info.height);
    let same_size = clips.iter().all(|c| (c.info.width, c.info.height) == size);
    let mut args: Vec<OsString> = vec!["-y".into()];
    if crop.is_none() && same_size {
        args.extend(copy_args(&parts)?);
    } else {
        args.extend(encode_args(settings, &parts, size, crop.as_deref()));
    }
    args.extend(["-movflags", "+faststart"].map(OsString::from));
    args.push(output.into());
    ffmpeg::run(&settings.ffmpeg, &args)
}

struct Parts {
    directory: PathBuf,
    files: Vec<PathBuf>,
}

impl Parts {
    fn write(clips: &[Clip], output: &Path) -> Result<Self, MediaError> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let mut directory = output.as_os_str().to_owned();
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        directory.push(format!(".{}-{sequence}.parts", std::process::id()));
        let directory = PathBuf::from(directory);
        fs::create_dir(&directory)?;
        let mut parts = Self {
            directory,
            files: Vec::new(),
        };
        for (index, clip) in clips.iter().enumerate() {
            let file = parts.directory.join(format!("{index}.mp4"));
            fs::write(&file, &clip.bytes)?;
            parts.files.push(file);
        }
        Ok(parts)
    }
}

impl Drop for Parts {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.directory).ok();
    }
}

fn copy_args(parts: &Parts) -> Result<Vec<OsString>, MediaError> {
    if let [only] = parts.files.as_slice() {
        return Ok(vec!["-i".into(), only.into(), "-c".into(), "copy".into()]);
    }
    let list = parts.directory.join("list.txt");
    let entries: String = (0..parts.files.len())
        .map(|index| format!("file '{index}.mp4'\n"))
        .collect();
    fs::write(&list, entries)?;
    let mut args: Vec<OsString> = ["-f", "concat", "-i"].map(OsString::from).to_vec();
    args.push(list.into());
    args.extend(["-c", "copy"].map(OsString::from));
    Ok(args)
}

fn encode_args(
    settings: &EncodeSettings,
    parts: &Parts,
    (width, height): (u32, u32),
    crop: Option<&str>,
) -> Vec<OsString> {
    let mut args = Vec::new();
    let mut graph = String::new();
    let mut inputs = String::new();
    for (index, file) in parts.files.iter().enumerate() {
        args.extend([OsString::from("-i"), file.into()]);
        graph += &format!(
            "[{index}:v]scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},setsar=1[v{index}];"
        );
        inputs += &format!("[v{index}][{index}:a]");
    }
    let count = parts.files.len();
    graph += &format!("{inputs}concat=n={count}:v=1:a=1[joined][a];");
    graph += &format!("[joined]{}[v]", crop.unwrap_or("null"));
    args.extend(
        [
            "-filter_complex",
            &graph,
            "-map",
            "[v]",
            "-map",
            "[a]",
            "-fps_mode",
            "passthrough",
            "-enc_time_base:v",
            "1:90000",
        ]
        .map(OsString::from),
    );
    let output = settings.encoder.output_args(settings.bitrate_mbps);
    args.extend(output.into_iter().map(OsString::from));
    args
}
