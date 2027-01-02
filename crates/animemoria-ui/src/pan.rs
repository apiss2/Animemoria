use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use animemoria_core::{PixelRect, Size};
use animemoria_ipc::Tools;
use animemoria_media::{Cut, Picture, read_pictures};
use animemoria_stitch::{Alignment, Canvas, Frame, Mode, Region, StitchError, align};

use crate::{Crop, EditError, Video};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanSource {
    pub path: PathBuf,
    pub range: Range<Duration>,
    pub area: PixelRect,
}

impl PanSource {
    pub fn new(video: &Video) -> Self {
        let (start, end) = video.range();
        Self {
            path: video.path().to_owned(),
            range: start..end,
            area: video.crop.rect(),
        }
    }
}

fn frame(picture: Picture) -> Result<Frame, EditError> {
    Ok(Frame::new(
        picture.width as usize,
        picture.height as usize,
        picture.rgb,
    )?)
}

const RATE: u32 = 15;

pub fn pan_size(length: Duration, area: PixelRect) -> Result<(u32, u32), EditError> {
    const MAX_DURATION: Duration = Duration::from_secs(15);
    const FRAGMENT_SLACK: Duration = Duration::from_secs(1);
    const BYTES_MAX: u64 = 1_200_000_000;
    const LONG_SIDES: [u32; 4] = [1920, 1600, 1280, 960];
    if length > MAX_DURATION + FRAGMENT_SLACK {
        return Err(EditError::TooLong);
    }
    let frames = (length.as_secs_f64() * f64::from(RATE)).ceil() as u64;
    let longest = area.width.max(area.height);
    let fitted = |limit: u32| {
        if longest <= limit {
            return (area.width, area.height);
        }
        let scaled = |side: u32| {
            let side = u64::from(side) * u64::from(limit) / u64::from(longest);
            (side as u32 & !1).max(2)
        };
        (scaled(area.width), scaled(area.height))
    };
    let affordable = |&(width, height): &(u32, u32)| {
        frames * u64::from(width) * u64::from(height) * 3 <= BYTES_MAX
    };
    LONG_SIDES
        .into_iter()
        .map(fitted)
        .find(affordable)
        .ok_or(EditError::TooLong)
}

pub fn extract(tools: &Tools, source: &PanSource) -> Result<Vec<Frame>, EditError> {
    const FRAMES_MAX: usize = 250;
    let length = source.range.end.saturating_sub(source.range.start);
    let cut = Cut {
        range: source.range.clone(),
        area: source.area,
        size: pan_size(length, source.area)?,
        rate: Some(RATE),
    };
    let mut frames: Vec<Frame> = Vec::new();
    for picture in read_pictures(&tools.ffmpeg, &source.path, &cut)? {
        let next = frame(picture?)?;
        if frames.last().is_none_or(|last| last.differs_from(&next)) {
            if frames.len() == FRAMES_MAX {
                return Err(EditError::TooLong);
            }
            frames.push(next);
        }
    }
    Ok(frames)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanView {
    pub x: usize,
    pub y: usize,
    pub step: usize,
}

impl PanView {
    pub fn dragged(self, area: PixelRect, (x, y): (f32, f32), zoom: f32) -> Self {
        let moved = |start: usize, by: f32, length: u32| {
            let next = start as f64 - f64::from(by / zoom) * self.step as f64;
            next.clamp(0.0, f64::from(length.saturating_sub(1))) as usize
        };
        Self {
            x: moved(self.x, x, area.width),
            y: moved(self.y, y, area.height),
            ..self
        }
    }
}

#[derive(Clone)]
pub struct Composite {
    frames: Arc<Vec<Frame>>,
    alignment: Arc<Alignment>,
    mode: Mode,
    canvas: Arc<Canvas>,
}

pub fn compose_pan(frames: Vec<Frame>) -> Result<Composite, EditError> {
    let alignment = align(&frames).map_err(|error| match error {
        StitchError::NoMotion => EditError::Motionless,
        other => other.into(),
    })?;
    let mode = Mode::Seam;
    let canvas = Canvas::new(&frames, &alignment.fixed, &alignment.placements, &mode)?;
    Ok(Composite {
        frames: Arc::new(frames),
        alignment: Arc::new(alignment),
        mode,
        canvas: Arc::new(canvas),
    })
}

impl Composite {
    pub fn size(&self) -> (usize, usize) {
        self.canvas.size()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn use_mode(&mut self, mode: Mode) -> Result<(), EditError> {
        self.canvas = Arc::new(Canvas::new(
            &self.frames,
            &self.alignment.fixed,
            &self.alignment.placements,
            &mode,
        )?);
        self.mode = mode;
        Ok(())
    }

    pub fn crop(&self) -> Crop {
        let (width, height) = self.size();
        Crop::full(Size {
            width: width as u32,
            height: height as u32,
        })
    }

    pub fn whole(&self, area: PixelRect, (width, height): (usize, usize)) -> PanView {
        let (across, down) = (area.width as usize, area.height as usize);
        PanView {
            x: 0,
            y: 0,
            step: across.div_ceil(width).max(down.div_ceil(height)).max(1),
        }
    }

    pub fn shown(
        &self,
        area: PixelRect,
        view: PanView,
        (width, height): (usize, usize),
    ) -> Picture {
        let shown = |length: u32, start: usize, limit: usize| {
            let length = (length as usize).max(1);
            (length - start.min(length - 1))
                .div_ceil(view.step)
                .min(limit)
        };
        let size = (
            shown(area.width, view.x, width),
            shown(area.height, view.y, height),
        );
        let origin = (area.x as usize + view.x, area.y as usize + view.y);
        let rgba = self.canvas.render(origin, size, view.step);
        Picture {
            width: size.0 as u32,
            height: size.1 as u32,
            rgb: rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
        }
    }

    pub fn save(
        &self,
        path: &Path,
        area: PixelRect,
        progress: impl FnMut(f32),
    ) -> Result<(), EditError> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let region = Region {
            x: area.x as usize,
            y: area.y as usize,
            width: area.width as usize,
            height: area.height as usize,
        };
        Ok(self.canvas.write_png_region(path, region, progress)?)
    }

    pub fn pixels(&self, area: PixelRect) -> Picture {
        let view = PanView {
            x: 0,
            y: 0,
            step: 1,
        };
        self.shown(area, view, (area.width as usize, area.height as usize))
    }
}
