use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use animemoria_core::{PixelRect, Size};
use animemoria_ipc::Tools;
use animemoria_media::{Cut, Picture, read_pictures};
use animemoria_stitch::{Alignment, Area, Canvas, Frame, Mode, Placement, align, segments};

use crate::{EditError, Video};

const SURVEY_RATE: u32 = 8;
const SURVEY_WIDTH: u32 = 320;
const FRAMES_MAX: usize = 300;
const BYTES_MAX: usize = 1_200_000_000;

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

pub fn candidates(tools: &Tools, video: &Video) -> Result<Vec<Range<Duration>>, EditError> {
    let (width, height) = video.size();
    let area = video.crop.rect();
    let across = area.width.clamp(32, SURVEY_WIDTH);
    let down =
        (u64::from(area.height) * u64::from(across) / u64::from(area.width.max(1))).max(32) as u32;
    let cut = Cut {
        range: Duration::ZERO..video.duration(),
        area: PixelRect {
            width: area.width.min(width),
            height: area.height.min(height),
            ..area
        },
        size: (across, down),
        rate: Some(SURVEY_RATE),
    };
    let mut failure = None;
    let frames = read_pictures(&tools.ffmpeg, video.path(), &cut)?.map_while(|picture| {
        picture
            .map_err(EditError::from)
            .and_then(frame)
            .map_err(|error| failure = Some(error))
            .ok()
    });
    let found = segments(frames);
    if let Some(error) = failure {
        return Err(error);
    }
    let at = |index: usize| Duration::from_secs(1) * index as u32 / SURVEY_RATE;
    Ok(found
        .into_iter()
        .map(|range| at(range.start)..at(range.end).min(video.duration()))
        .collect())
}

pub fn extract(tools: &Tools, source: &PanSource) -> Result<Vec<Frame>, EditError> {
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
    placements: Vec<Placement>,
    excluded: BTreeSet<usize>,
    references: BTreeSet<usize>,
    mode: Mode,
    approved: bool,
    canvas: Arc<Canvas>,
}

pub fn compose_pan(frames: Vec<Frame>, masks: &[Area]) -> Result<Composite, EditError> {
    let alignment = align(&frames, masks)?;
    let placements = alignment.placements.clone();
    let canvas = Canvas::new(&frames, &alignment.fixed, &placements, &Mode::Background)?;
    Ok(Composite {
        frames: Arc::new(frames),
        alignment: Arc::new(alignment),
        placements,
        excluded: BTreeSet::new(),
        references: BTreeSet::new(),
        mode: Mode::Background,
        approved: false,
        canvas: Arc::new(canvas),
    })
}

impl Composite {
    pub fn count(&self) -> usize {
        self.placements.len()
    }

    pub fn size(&self) -> (usize, usize) {
        self.canvas.size()
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn source_size(&self) -> Size {
        Size {
            width: self.frames[0].width() as u32,
            height: self.frames[0].height() as u32,
        }
    }

    pub fn frame(&self, index: usize) -> Picture {
        let frame = &self.frames[self.placements[index].frame];
        Picture {
            width: frame.width() as u32,
            height: frame.height() as u32,
            rgb: frame.rgb().to_vec(),
        }
    }

    pub fn confident(&self) -> bool {
        self.alignment.confident()
    }

    pub fn doubts(&self) -> Vec<(usize, animemoria_stitch::Reason)> {
        self.alignment
            .issues
            .iter()
            .filter_map(|issue| {
                let index = self.placements.iter().position(|p| p.frame == issue.to)?;
                Some((index, issue.reason))
            })
            .collect()
    }

    pub fn approve(&mut self) {
        self.approved = true;
    }

    pub fn approved(&self) -> bool {
        self.approved || self.confident()
    }

    pub fn excluded(&self, index: usize) -> bool {
        self.excluded.contains(&index)
    }

    pub fn reference(&self, index: usize) -> bool {
        self.references.contains(&index)
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    pub fn nudge(&mut self, index: usize, dx: f64, dy: f64) -> Result<(), EditError> {
        let mut next = self.clone();
        for (at, placement) in next.placements.iter_mut().enumerate() {
            if at == index {
                placement.x += dx;
                placement.y += dy;
            }
        }
        self.adopt(next)
    }

    pub fn toggle_excluded(&mut self, index: usize) -> Result<(), EditError> {
        let mut next = self.clone();
        if !next.excluded.remove(&index) {
            next.excluded.insert(index);
        }
        self.adopt(next)
    }

    pub fn toggle_reference(&mut self, index: usize) -> Result<(), EditError> {
        let mut next = self.clone();
        if !next.references.remove(&index) {
            next.references.insert(index);
        }
        if matches!(next.mode, Mode::Keep(_)) {
            next.mode = Mode::Keep(Vec::new());
        }
        self.adopt(next)
    }

    pub fn use_mode(&mut self, mode: Mode) -> Result<(), EditError> {
        let mut next = self.clone();
        next.mode = mode;
        self.adopt(next)
    }

    fn adopt(&mut self, mut next: Self) -> Result<(), EditError> {
        if matches!(next.mode, Mode::Keep(_)) {
            let chosen = next.references.iter().map(|i| next.placements[*i].frame);
            next.mode = Mode::Keep(chosen.collect());
        }
        let used: Vec<Placement> = next
            .placements
            .iter()
            .enumerate()
            .filter(|(index, _)| !next.excluded.contains(index))
            .map(|(_, placement)| *placement)
            .collect();
        next.canvas = Arc::new(Canvas::new(
            &next.frames,
            &next.alignment.fixed,
            &used,
            &next.mode,
        )?);
        *self = next;
        Ok(())
    }

    pub fn outline(&self, index: usize) -> PixelRect {
        let used = || {
            self.placements
                .iter()
                .enumerate()
                .filter(|(at, _)| !self.excluded.contains(at))
                .map(|(_, p)| p)
        };
        let left = used().map(|p| p.x.round() as i64).min().unwrap_or(0);
        let top = used().map(|p| p.y.round() as i64).min().unwrap_or(0);
        let placement = self.placements[index];
        let Size { width, height } = self.source_size();
        PixelRect {
            x: (placement.x.round() as i64 - left).max(0) as u32,
            y: (placement.y.round() as i64 - top).max(0) as u32,
            width,
            height,
        }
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
        if !self.approved() {
            return Err(EditError::Unconfirmed);
        }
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
