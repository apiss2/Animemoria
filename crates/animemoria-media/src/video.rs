use std::path::Path;
use std::time::Duration;

use crate::{MediaError, command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

pub fn probe(ffmpeg: &Path, input: &Path) -> Result<VideoInfo, MediaError> {
    let output = command(ffmpeg)
        .args(["-v", "info", "-i"])
        .arg(input)
        .output()?;
    let report = String::from_utf8_lossy(&output.stderr);
    described(&report).ok_or_else(|| {
        let reason = report.lines().last().unwrap_or_default();
        MediaError::Encoder(reason.to_owned())
    })
}

fn described(report: &str) -> Option<VideoInfo> {
    let video = report.lines().find(|line| line.contains(": Video: "))?;
    let (width, height) = video.split([',', ' ']).find_map(|word| {
        let (width, height) = word.split_once('x')?;
        let width: u32 = width.parse().ok().filter(|w| *w > 0)?;
        Some((width, height.parse().ok()?))
    })?;
    let duration = report
        .split_once("Duration: ")
        .and_then(|(_, rest)| clock(rest.split(',').next()?))
        .unwrap_or_default();
    Some(VideoInfo {
        width,
        height,
        duration,
    })
}

fn clock(text: &str) -> Option<Duration> {
    let seconds = text.split(':').try_fold(0.0, |total, part| {
        Some(total * 60.0 + part.parse::<f64>().ok()?)
    })?;
    Duration::try_from_secs_f64(seconds).ok()
}

pub fn picture_at(
    ffmpeg: &Path,
    input: &Path,
    time: Duration,
    (width, height): (u32, u32),
) -> Result<Picture, MediaError> {
    let output = command(ffmpeg)
        .arg("-ss")
        .arg(format!("{:.6}", time.as_secs_f64()))
        .arg("-i")
        .arg(input)
        .args(["-frames:v", "1", "-vf"])
        .arg(format!("scale={width}:{height}:in_range=auto:out_range=pc"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()?;
    if output.stdout.len() != width as usize * height as usize * 3 {
        let reason = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(MediaError::Encoder(reason));
    }
    Ok(Picture {
        width,
        height,
        rgb: output.stdout,
    })
}
