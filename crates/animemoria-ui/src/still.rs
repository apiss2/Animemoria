use std::path::Path;
use std::time::Duration;

use animemoria_core::{PixelRect, Size};
use animemoria_ipc::Tools;
use animemoria_media::{Candidates, Picture, picture_at, probe, read_candidates, rgb, write_png};

use crate::{Crop, EditError};

#[derive(Debug, Clone)]
enum Source {
    Frames(Candidates),
    Picture(Picture),
}

#[derive(Debug, Clone)]
pub struct Still {
    source: Source,
    index: usize,
    pub crop: Crop,
}

impl Still {
    pub fn open(tools: &Tools, path: &Path, candidates: Option<&Path>) -> Result<Self, EditError> {
        if let Some(directory) = candidates.filter(|d| d.is_dir()) {
            let found = read_candidates(directory)?;
            let picture = &found.frames[found.selected].picture;
            let bounds = Size {
                width: picture.width,
                height: picture.height,
            };
            return Ok(Self {
                index: found.selected,
                crop: Crop::new(bounds, found.region),
                source: Source::Frames(found),
            });
        }
        let info = probe(&tools.ffmpeg, path)?;
        let picture = picture_at(
            &tools.ffmpeg,
            path,
            Duration::ZERO,
            (info.width, info.height),
        )?;
        let bounds = Size {
            width: picture.width,
            height: picture.height,
        };
        Ok(Self {
            source: Source::Picture(picture),
            index: 0,
            crop: Crop::full(bounds),
        })
    }

    pub fn count(&self) -> usize {
        match &self.source {
            Source::Frames(found) => found.frames.len(),
            Source::Picture(_) => 1,
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn offset_seconds(&self) -> f64 {
        match &self.source {
            Source::Frames(found) => found.frames[self.index].offset_micros as f64 / 1e6,
            Source::Picture(_) => 0.0,
        }
    }

    pub fn step(&mut self, by: isize) {
        let last = self.count() - 1;
        self.index = self.index.saturating_add_signed(by).min(last);
    }

    pub fn picture(&self) -> Result<Picture, EditError> {
        match &self.source {
            Source::Frames(found) => {
                let frame = &found.frames[self.index].picture;
                let region = PixelRect {
                    x: 0,
                    y: 0,
                    width: frame.width,
                    height: frame.height,
                };
                Ok(Picture {
                    width: frame.width,
                    height: frame.height,
                    rgb: rgb(frame, region)?,
                })
            }
            Source::Picture(picture) => Ok(picture.clone()),
        }
    }

    pub fn cropped(&self) -> Result<Picture, EditError> {
        Ok(cut(&self.picture()?, self.crop.rect()))
    }

    pub fn save(&self, path: &Path) -> Result<Picture, EditError> {
        let picture = self.cropped()?;
        write(&picture, path)?;
        Ok(picture)
    }
}

pub(crate) fn cut(whole: &Picture, rect: PixelRect) -> Picture {
    let stride = whole.width as usize * 3;
    let rgb = whole
        .rgb
        .chunks_exact(stride)
        .skip(rect.y as usize)
        .take(rect.height as usize)
        .flat_map(|row| &row[rect.x as usize * 3..(rect.x + rect.width) as usize * 3])
        .copied()
        .collect();
    Picture {
        width: rect.width,
        height: rect.height,
        rgb,
    }
}

pub(crate) fn write(picture: &Picture, path: &Path) -> Result<(), EditError> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    write_png(&picture.rgb, picture.width, picture.height, path)?;
    Ok(())
}
