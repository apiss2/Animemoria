use std::io;

mod candidates;
mod export;
mod ffmpeg;
mod matroska;
mod mp4;
mod raw;
mod recorder;
mod ring;
mod shared;
mod still;
mod video;

pub use candidates::{Candidate, Candidates, read_candidates, write_candidates};
pub use export::{CropRatio, export, trim};
pub use ffmpeg::{VideoEncoder, command, detect_encoder, first_usable};
pub use matroska::{AudioFormat, MatroskaWriter, PixelLayout, Track, VideoFormat};
pub use raw::{RawFrame, RawFrameRing};
pub use recorder::{EncodeSettings, Monotonic, Recorder};
pub use ring::{ClipInfo, FragmentRing, RingError};
pub use shared::{Clip, Snapshot};
pub use still::{rgb, write_png};
pub use video::{Cut, Picture, Pictures, VideoInfo, picture_at, probe, read_pictures};

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Ring(#[from] RingError),
    #[error("FFmpeg failed: {0}")]
    Encoder(String),
    #[error("no usable H.264 encoder")]
    NoEncoder,
    #[error("recording did not reach the requested time")]
    NotCovered,
    #[error("picture is not a complete NV12 frame")]
    InvalidFrame,
    #[error("picture cannot be written: {0}")]
    Png(#[from] png::EncodingError),
    #[error("nothing to export")]
    EmptyClip,
    #[error("crop is not inside the picture")]
    InvalidCrop,
}
