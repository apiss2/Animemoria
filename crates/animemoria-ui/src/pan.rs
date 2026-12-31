use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use animemoria_core::PixelRect;
use animemoria_ipc::Tools;
use animemoria_media::{Cut, Picture, read_pictures};
use animemoria_stitch::{Alignment, Canvas, Frame, Mode, StitchError, align};

use crate::{EditError, Video};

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

pub fn extract(tools: &Tools, source: &PanSource) -> Result<Vec<Frame>, EditError> {
    const FRAMES_MAX: usize = 300;
    const BYTES_MAX: usize = 1_200_000_000;
    let PixelRect { width, height, .. } = source.area;
    let cut = Cut {
        range: source.range.clone(),
        area: source.area,
        size: (width, height),
        rate: None,
    };
    let limit = (BYTES_MAX / (width as usize * height as usize * 3).max(1)).min(FRAMES_MAX);
    let mut frames: Vec<Frame> = Vec::new();
    for picture in read_pictures(&tools.ffmpeg, &source.path, &cut)? {
        let next = frame(picture?)?;
        if frames.last().is_none_or(|last| last.differs_from(&next)) {
            if frames.len() == limit {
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
    let mode = Mode::Background;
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

    pub fn whole(&self, (width, height): (usize, usize)) -> PanView {
        let (across, down) = self.size();
        PanView {
            x: 0,
            y: 0,
            step: across.div_ceil(width).max(down.div_ceil(height)).max(1),
        }
    }

    pub fn shown(&self, view: PanView, (width, height): (usize, usize)) -> Picture {
        let (across, down) = self.size();
        let shown = |length: usize, start: usize, limit: usize| {
            (length - start.min(length - 1))
                .div_ceil(view.step)
                .min(limit)
        };
        let size = (shown(across, view.x, width), shown(down, view.y, height));
        let rgba = self.canvas.render((view.x, view.y), size, view.step);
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

    pub fn save(&self, path: &Path, progress: impl FnMut(f32)) -> Result<(), EditError> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        Ok(self.canvas.write_png(path, progress)?)
    }

    pub fn pixels(&self) -> Picture {
        self.shown(
            PanView {
                x: 0,
                y: 0,
                step: 1,
            },
            self.size(),
        )
    }
}
