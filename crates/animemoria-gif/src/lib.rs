mod decode;
mod encode;
mod frames;
#[cfg(test)]
mod tests;

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use animemoria_media::{CropRatio, MediaError};

use crate::frames::ping_pong;

pub const LONGEST: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Looping {
    #[default]
    Forever,
    Once,
    PingPong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GifQuality {
    Low,
    Medium,
    #[default]
    High,
    Best,
}

impl GifQuality {
    fn frames_per_second(self) -> u32 {
        match self {
            Self::Low => 10,
            Self::Medium => 15,
            Self::High => 24,
            Self::Best => 30,
        }
    }

    fn colors(self) -> u16 {
        match self {
            Self::Low => 64,
            Self::Medium => 128,
            Self::High | Self::Best => 256,
        }
    }

    fn dither(self) -> &'static str {
        match self {
            Self::Low => "bayer:bayer_scale=5",
            Self::Medium | Self::High => "bayer:bayer_scale=3",
            Self::Best => "floyd_steinberg",
        }
    }
}

#[derive(Debug, Clone)]
pub struct GifRequest {
    pub ffmpeg: PathBuf,
    pub input: PathBuf,
    pub start: Duration,
    pub length: Duration,
    pub crop: Option<CropRatio>,
    pub width: Option<u32>,
    pub looping: Looping,
    pub quality: GifQuality,
}

impl GifRequest {
    pub fn new(ffmpeg: PathBuf, input: PathBuf) -> Self {
        Self {
            ffmpeg,
            input,
            start: Duration::ZERO,
            length: LONGEST,
            crop: None,
            width: Some(640),
            looping: Looping::Forever,
            quality: GifQuality::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifReport {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum GifError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("video cannot be read: {0}")]
    Decode(String),
    #[error("GIF cannot be made: {0}")]
    Encode(String),
    #[error("no picture in the chosen range")]
    Empty,
}

pub fn export(request: &GifRequest, output: &Path) -> Result<GifReport, GifError> {
    let animation = decode::read(request)?;
    let (width, height) = (animation.width, animation.height);
    let frames = match request.looping {
        Looping::PingPong => ping_pong(animation.frames),
        Looping::Forever | Looping::Once => animation.frames,
    };
    let data = encode::gif(
        &request.ffmpeg,
        frames,
        (width, height),
        request.quality,
        request.looping,
    )?;
    encode::store(&data, output)?;
    Ok(GifReport {
        bytes: data.len() as u64,
        width,
        height,
    })
}
