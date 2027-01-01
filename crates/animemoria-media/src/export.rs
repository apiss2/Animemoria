use std::ffi::OsString;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
    pub fn filter(self) -> Result<String, MediaError> {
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
        let (right, bottom) = (x + width, y + height);
        let first = |size: &str, start: f64| format!("ceil({size}*{start}/2-0.001)*2");
        let (left, top) = (first("iw", x), first("ih", y));
        Ok(format!(
            "crop=floor(iw*{right}/2+0.001)*2-{left}:floor(ih*{bottom}/2+0.001)*2-{top}:{left}:{top}"
        ))
    }
}

pub fn export(settings: &EncodeSettings, clips: &[Clip], output: &Path) -> Result<(), MediaError> {
    let Some(last) = clips.last() else {
        return Err(MediaError::EmptyClip);
    };
    let filters = clips
        .iter()
        .map(|clip| clip.info.crop.map(CropRatio::filter).transpose())
        .collect::<Result<Vec<_>, _>>()?;
    let parts = Parts::write(clips, output)?;
    let framing = |c: &Clip| (c.info.width, c.info.height, c.info.crop);
    let uniform = clips.iter().all(|c| framing(c) == framing(last));
    let mut args: Vec<OsString> = vec!["-y".into()];
    if !uniform {
        args.extend(encode_args(settings, &parts, shown_size(last), &filters));
    } else {
        args.extend(input_args(&parts)?);
        match filters.last().and_then(Option::as_deref) {
            Some(crop) => args.extend(crop_args(settings, crop)),
            None => args.extend(["-c", "copy"].map(OsString::from)),
        }
    }
    args.extend(["-movflags", "+faststart"].map(OsString::from));
    args.push(output.into());
    ffmpeg::run(&settings.ffmpeg, &args)
}

pub fn trim(
    settings: &EncodeSettings,
    input: &Path,
    range: Range<Duration>,
    crop: Option<CropRatio>,
    output: &Path,
) -> Result<(), MediaError> {
    if range.end <= range.start {
        return Err(MediaError::EmptyClip);
    }
    let crop = crop.map(CropRatio::filter).transpose()?;
    let even = "crop=trunc(iw/2)*2:trunc(ih/2)*2";
    let mut args: Vec<OsString> = vec!["-y".into(), "-ss".into()];
    args.push(seconds(range.start));
    args.push("-i".into());
    args.push(input.into());
    args.push("-t".into());
    args.push(seconds(range.end - range.start));
    args.extend(["-map", "0:v:0", "-map", "0:a:0?", "-vf"].map(OsString::from));
    args.push(crop.as_deref().unwrap_or(even).into());
    args.extend(["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"].map(OsString::from));
    let encoding = settings.encoder.output_args(settings.bitrate_mbps);
    args.extend(encoding.into_iter().map(OsString::from));
    args.extend(["-movflags", "+faststart"].map(OsString::from));
    args.push(output.into());
    ffmpeg::run(&settings.ffmpeg, &args)
}

fn shown_size(clip: &Clip) -> (u32, u32) {
    let inside = |length: u32, start: f64, ratio: f64| {
        let half = f64::from(length) / 2.0;
        let first = (half * start - 0.001).ceil();
        let end = (half * (start + ratio) + 0.001).floor();
        (end - first) as u32 * 2
    };
    let (x, y, width, height) = clip.info.crop.map_or((0.0, 0.0, 1.0, 1.0), |crop| {
        (crop.x, crop.y, crop.width, crop.height)
    });
    (
        inside(clip.info.width, x, width),
        inside(clip.info.height, y, height),
    )
}

fn seconds(time: Duration) -> OsString {
    format!("{:.6}", time.as_secs_f64()).into()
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

fn input_args(parts: &Parts) -> Result<Vec<OsString>, MediaError> {
    if let [only] = parts.files.as_slice() {
        return Ok(vec!["-i".into(), only.into()]);
    }
    let list = parts.directory.join("list.txt");
    let entries: String = (0..parts.files.len())
        .map(|index| format!("file '{index}.mp4'\n"))
        .collect();
    fs::write(&list, entries)?;
    let mut args: Vec<OsString> = ["-f", "concat", "-i"].map(OsString::from).to_vec();
    args.push(list.into());
    Ok(args)
}

fn crop_args(settings: &EncodeSettings, crop: &str) -> Vec<OsString> {
    let timing = ["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"];
    let mut args: Vec<OsString> = ["-vf", crop, "-c:a", "copy"].map(OsString::from).to_vec();
    args.extend(timing.map(OsString::from));
    let encoding = settings.encoder.file_args(settings.bitrate_mbps);
    args.extend(encoding.into_iter().map(OsString::from));
    args
}

fn encode_args(
    settings: &EncodeSettings,
    parts: &Parts,
    (width, height): (u32, u32),
    crops: &[Option<String>],
) -> Vec<OsString> {
    let mut args = Vec::new();
    let mut graph = String::new();
    let mut inputs = String::new();
    for (index, (file, crop)) in parts.files.iter().zip(crops).enumerate() {
        args.extend([OsString::from("-i"), file.into()]);
        let crop = crop.as_deref().unwrap_or("null");
        graph += &format!(
            "[{index}:v]{crop},scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},setsar=1[v{index}];"
        );
        inputs += &format!("[v{index}][{index}:a]");
    }
    let count = parts.files.len();
    graph += &format!("{inputs}concat=n={count}:v=1:a=1[v][a]");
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
