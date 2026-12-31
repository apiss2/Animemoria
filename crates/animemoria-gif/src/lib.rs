mod decode;
mod delay;
mod encode;
mod error;
mod frames;
mod plan;

use std::path::{Path, PathBuf};
use std::time::Duration;

use animemoria_media::CropRatio;

pub use delay::delays;
pub use error::GifError;
pub use frames::{Frame, dedupe, ping_pong};
pub use plan::Attempt;

pub const LONGEST: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Looping {
    #[default]
    Forever,
    Once,
    PingPong,
}

#[derive(Debug, Clone)]
pub struct GifRequest {
    pub ffmpeg: PathBuf,
    pub input: PathBuf,
    pub start: Duration,
    pub length: Duration,
    pub crop: Option<CropRatio>,
    pub width: u32,
    pub looping: Looping,
    pub max_bytes: Option<u64>,
}

impl GifRequest {
    pub fn new(ffmpeg: PathBuf, input: PathBuf) -> Self {
        Self {
            ffmpeg,
            input,
            start: Duration::ZERO,
            length: LONGEST,
            crop: None,
            width: 640,
            looping: Looping::Forever,
            max_bytes: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifReport {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
}

pub fn export(request: &GifRequest, output: &Path) -> Result<GifReport, GifError> {
    let mut attempt = Attempt::first(request.width);
    loop {
        let animation = decode::read(request, attempt)?;
        let (width, height) = (animation.width, animation.height);
        attempt.width = width;
        let frames = match request.looping {
            Looping::PingPong => ping_pong(animation.frames),
            Looping::Forever | Looping::Once => animation.frames,
        };
        let data = encode::gif(
            &request.ffmpeg,
            frames,
            width,
            height,
            attempt.colors,
            request.looping,
        )?;
        let bytes = data.len() as u64;
        match request.max_bytes.filter(|limit| bytes > *limit) {
            None => {
                encode::store(&data, output)?;
                return Ok(GifReport {
                    bytes,
                    width,
                    height,
                });
            }
            Some(limit) => attempt = attempt.smaller(bytes, limit).ok_or(GifError::TooLarge)?,
        }
    }
}
