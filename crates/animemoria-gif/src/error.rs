use std::io;

use animemoria_media::MediaError;

#[derive(Debug, thiserror::Error)]
pub enum GifError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("video cannot be read: {0}")]
    Decode(String),
    #[error("GIF cannot be made: {0}")]
    Encode(#[from] gifski::Error),
    #[error("no picture in the chosen range")]
    Empty,
    #[error("GIF does not fit in the size limit")]
    TooLarge,
}
