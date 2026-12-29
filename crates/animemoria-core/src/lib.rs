mod framing;

pub use framing::{
    AspectMode, FramingError, NormRect, PixelRect, Size, VideoElement, crop, detect_content,
    video_content_rect, viewport_origin,
};
