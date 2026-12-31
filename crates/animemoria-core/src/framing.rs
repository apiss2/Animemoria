use thiserror::Error;

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum FramingError {
    #[error("size must be non-zero")]
    EmptySize,
    #[error("rectangle is not inside the unit square")]
    OutOfRange,
    #[error("rectangle does not lie inside the window")]
    OutsideWindow,
    #[error("luma buffer length does not match its size")]
    BufferMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    fn whole(size: Size) -> Self {
        Self {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        }
    }

    fn fits(self, size: Size) -> bool {
        self.width > 0
            && self.height > 0
            && u64::from(self.x) + u64::from(self.width) <= u64::from(size.width)
            && u64::from(self.y) + u64::from(self.height) <= u64::from(size.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl NormRect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Result<Self, FramingError> {
        let inside = x >= 0.0
            && y >= 0.0
            && width > 0.0
            && height > 0.0
            && x + width <= 1.0
            && y + height <= 1.0;
        if inside {
            Ok(Self {
                x,
                y,
                width,
                height,
            })
        } else {
            Err(FramingError::OutOfRange)
        }
    }

    fn within(self, region: PixelRect) -> PixelRect {
        let edge =
            |origin: u32, length: u32, at: f64| origin + (at * f64::from(length)).round() as u32;
        let left = edge(region.x, region.width, self.x);
        let top = edge(region.y, region.height, self.y);
        let right = edge(region.x, region.width, self.x + self.width);
        let bottom = edge(region.y, region.height, self.y + self.height);
        PixelRect {
            x: left.min(region.x + region.width - 1),
            y: top.min(region.y + region.height - 1),
            width: (right - left).max(1),
            height: (bottom - top).max(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AspectMode {
    Auto,
    Wide,
    Standard,
    Free(NormRect),
    Uncropped,
}

impl AspectMode {
    const WIDE: f64 = 16.0 / 9.0;
    const STANDARD: f64 = 4.0 / 3.0;
}

pub fn crop(window: Size, video: PixelRect, mode: AspectMode) -> Result<PixelRect, FramingError> {
    if window.width == 0 || window.height == 0 {
        return Err(FramingError::EmptySize);
    }
    if !video.fits(window) {
        return Err(FramingError::OutsideWindow);
    }
    Ok(match mode {
        AspectMode::Auto => snap(video),
        AspectMode::Wide => inscribe(video, AspectMode::WIDE),
        AspectMode::Standard => inscribe(video, AspectMode::STANDARD),
        AspectMode::Free(rect) => rect.within(video),
        AspectMode::Uncropped => PixelRect::whole(window),
    })
}

fn snap(video: PixelRect) -> PixelRect {
    const SNAP_TOLERANCE: f64 = 0.02;
    let aspect = f64::from(video.width) / f64::from(video.height);
    [AspectMode::WIDE, AspectMode::STANDARD]
        .into_iter()
        .find(|target| (aspect / target - 1.0).abs() <= SNAP_TOLERANCE)
        .map_or(video, |target| inscribe(video, target))
}

fn inscribe(region: PixelRect, aspect: f64) -> PixelRect {
    let (width, height) = fit(f64::from(region.width), f64::from(region.height), aspect);
    let width = (width.round() as u32).clamp(1, region.width);
    let height = (height.round() as u32).clamp(1, region.height);
    PixelRect {
        x: region.x + (region.width - width) / 2,
        y: region.y + (region.height - height) / 2,
        width,
        height,
    }
}

fn fit(width: f64, height: f64, aspect: f64) -> (f64, f64) {
    if width / height > aspect {
        (height * aspect, height)
    } else {
        (width, width / aspect)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoElement {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub device_pixel_ratio: f64,
    pub viewport_origin: (u32, u32),
    pub intrinsic: Size,
}

pub fn video_content_rect(window: Size, element: VideoElement) -> Result<PixelRect, FramingError> {
    let VideoElement {
        left,
        top,
        width,
        height,
        device_pixel_ratio: ratio,
        viewport_origin,
        intrinsic,
    } = element;
    let positive = |value: f64| value.is_finite() && value > 0.0;
    if ![width, height, ratio].into_iter().all(positive)
        || intrinsic.width == 0
        || intrinsic.height == 0
    {
        return Err(FramingError::EmptySize);
    }
    let aspect = f64::from(intrinsic.width) / f64::from(intrinsic.height);
    let (content_width, content_height) = fit(width, height, aspect);
    let x = f64::from(viewport_origin.0) + (left + (width - content_width) / 2.0) * ratio;
    let y = f64::from(viewport_origin.1) + (top + (height - content_height) / 2.0) * ratio;
    let visible = |start: f64, length: f64, limit: u32| {
        let begin = start.round().clamp(0.0, f64::from(limit));
        let end = (start + length).round().clamp(0.0, f64::from(limit));
        (begin as u32, (end - begin) as u32)
    };
    let (x, width) = visible(x, content_width * ratio, window.width);
    let (y, height) = visible(y, content_height * ratio, window.height);
    let rect = PixelRect {
        x,
        y,
        width,
        height,
    };
    if rect.fits(window) {
        Ok(rect)
    } else {
        Err(FramingError::OutsideWindow)
    }
}

pub fn viewport_origin(
    client: PixelRect,
    inner: (f64, f64),
    device_pixel_ratio: f64,
) -> Result<(u32, u32), FramingError> {
    let positive = |value: f64| value.is_finite() && value > 0.0;
    if ![inner.0, inner.1, device_pixel_ratio]
        .into_iter()
        .all(positive)
    {
        return Err(FramingError::EmptySize);
    }
    let spare = |available: u32, css: f64| {
        let left = f64::from(available) - css * device_pixel_ratio;
        if left < -device_pixel_ratio {
            Err(FramingError::OutsideWindow)
        } else {
            Ok(left.max(0.0))
        }
    };
    let side = spare(client.width, inner.0)? / 2.0;
    let above = spare(client.height, inner.1)?;
    Ok((
        client.x + side.round() as u32,
        client.y + above.round() as u32,
    ))
}

pub fn detect_content(luma: &[u8], size: Size) -> Result<Option<PixelRect>, FramingError> {
    const BLACK_LUMA_MAX: u8 = 20;
    let (width, height) = (size.width as usize, size.height as usize);
    if width == 0 || height == 0 {
        return Err(FramingError::EmptySize);
    }
    if luma.len() != width * height {
        return Err(FramingError::BufferMismatch);
    }
    let lit = |value: &u8| *value > BLACK_LUMA_MAX;
    let lit_row = |y: usize| luma[y * width..(y + 1) * width].iter().any(lit);
    let lit_column = |x: usize| luma[x..].iter().step_by(width).any(lit);
    let (Some(top), Some(bottom), Some(left), Some(right)) = (
        (0..height).find(|&y| lit_row(y)),
        (0..height).rfind(|&y| lit_row(y)),
        (0..width).find(|&x| lit_column(x)),
        (0..width).rfind(|&x| lit_column(x)),
    ) else {
        return Ok(None);
    };
    Ok(Some(PixelRect {
        x: left as u32,
        y: top as u32,
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
    }))
}
