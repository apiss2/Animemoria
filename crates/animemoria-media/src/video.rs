use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;
use std::process::{Child, Stdio};
use std::thread::JoinHandle;
use std::time::Duration;

use animemoria_core::PixelRect;

use crate::ffmpeg::collect_errors;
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

pub struct Cut {
    pub range: Range<Duration>,
    pub area: PixelRect,
    pub size: (u32, u32),
    pub rate: Option<u32>,
}

pub struct Pictures {
    child: Child,
    errors: Option<JoinHandle<String>>,
    size: (u32, u32),
    done: bool,
}

pub fn read_pictures(ffmpeg: &Path, input: &Path, cut: &Cut) -> Result<Pictures, MediaError> {
    let PixelRect {
        x,
        y,
        width,
        height,
    } = cut.area;
    let (across, down) = cut.size;
    if cut.range.end <= cut.range.start || width == 0 || height == 0 || across == 0 || down == 0 {
        return Err(MediaError::EmptyClip);
    }
    let rate = cut
        .rate
        .map_or(String::new(), |rate| format!("fps={rate},"));
    let filter = format!("{rate}format=rgb24,crop={width}:{height}:{x}:{y},scale={across}:{down}");
    let mut child = command(ffmpeg)
        .arg("-ss")
        .arg(format!("{:.6}", cut.range.start.as_secs_f64()))
        .arg("-t")
        .arg(format!(
            "{:.6}",
            (cut.range.end - cut.range.start).as_secs_f64()
        ))
        .arg("-i")
        .arg(input)
        .args(["-map", "0:v:0", "-vf", &filter, "-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let errors = collect_errors(&mut child);
    Ok(Pictures {
        child,
        errors,
        size: cut.size,
        done: false,
    })
}

impl Pictures {
    fn read(&mut self) -> Result<Option<Picture>, MediaError> {
        let (width, height) = self.size;
        let mut rgb = vec![0; width as usize * height as usize * 3];
        let read = self
            .child
            .stdout
            .as_mut()
            .ok_or(io::ErrorKind::BrokenPipe.into())
            .and_then(|out| out.read_exact(&mut rgb));
        match read {
            Ok(()) => Ok(Some(Picture { width, height, rgb })),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                let failed = !self.child.wait()?.success();
                let reason = self.errors.take().and_then(|e| e.join().ok());
                if failed {
                    Err(MediaError::Encoder(reason.unwrap_or_default()))
                } else {
                    Ok(None)
                }
            }
            Err(error) => Err(error.into()),
        }
    }
}

impl Iterator for Pictures {
    type Item = Result<Picture, MediaError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let next = self.read().transpose();
        self.done = !matches!(next, Some(Ok(_)));
        next
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}
