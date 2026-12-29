use std::io;

use crate::RingError;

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
