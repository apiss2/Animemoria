use std::path::{Path, PathBuf};
use std::time::Duration;

use animemoria_core::Size;
use animemoria_gif::{GifQuality, GifReport, GifRequest, LONGEST, Looping};
use animemoria_ipc::Tools;
use animemoria_media::{
    AudioFormat, EncodeSettings, Picture, VideoEncoder, VideoInfo, picture_at, probe, trim,
};

use crate::still::{cut, write};
use crate::{Crop, EditError, Hold};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GifSize {
    Small,
    Medium,
    #[default]
    Large,
    Original,
}

impl GifSize {
    pub fn width(self) -> Option<u32> {
        match self {
            Self::Small => Some(320),
            Self::Medium => Some(480),
            Self::Large => Some(640),
            Self::Original => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GifChoice {
    pub looping: Looping,
    pub size: GifSize,
    pub quality: GifQuality,
}

#[derive(Debug, Clone)]
pub struct Video {
    path: PathBuf,
    info: VideoInfo,
    start: Duration,
    end: Duration,
    position: Duration,
    pub crop: Crop,
}

impl Video {
    const SHORTEST: Duration = Duration::from_millis(100);
    const PREVIEW_WIDTH: u32 = 960;

    pub fn open(tools: &Tools, path: &Path) -> Result<Self, EditError> {
        let info = probe(&tools.ffmpeg, path)?;
        let bounds = Size {
            width: info.width,
            height: info.height,
        };
        Ok(Self {
            path: path.to_owned(),
            info,
            start: Duration::ZERO,
            end: info.duration,
            position: Duration::ZERO,
            crop: Crop::full(bounds),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    pub fn duration(&self) -> Duration {
        self.info.duration
    }

    pub fn range(&self) -> (Duration, Duration) {
        (self.start, self.end)
    }

    pub fn position(&self) -> Duration {
        self.position
    }

    pub fn drag(&mut self, hold: Hold, time: Duration) {
        self.position = match hold {
            Hold::Start => {
                self.start_at(time);
                self.start
            }
            Hold::End => {
                self.end_at(time);
                self.end
            }
            Hold::Position => time.min(self.info.duration),
        };
    }

    pub fn start_at(&mut self, time: Duration) {
        self.start = time.min(self.info.duration.saturating_sub(Self::SHORTEST));
        self.end = self.end.max(self.start + Self::SHORTEST);
    }

    pub fn end_at(&mut self, time: Duration) {
        self.end = time.min(self.info.duration).max(Self::SHORTEST);
        self.start = self.start.min(self.end.saturating_sub(Self::SHORTEST));
    }

    pub fn preview(&self, tools: &Tools, time: Duration) -> Result<Picture, EditError> {
        let width = self.info.width.min(Self::PREVIEW_WIDTH);
        let height = (u64::from(self.info.height) * u64::from(width) / u64::from(self.info.width))
            .max(1) as u32;
        self.picture(tools, time, (width, height))
    }

    pub fn save_frame(&self, tools: &Tools, output: &Path) -> Result<Picture, EditError> {
        let whole = self.picture(tools, self.position, self.size())?;
        let picture = cut(&whole, self.crop.rect());
        write(&picture, output)?;
        Ok(picture)
    }

    fn picture(
        &self,
        tools: &Tools,
        time: Duration,
        size: (u32, u32),
    ) -> Result<Picture, EditError> {
        let last = self.info.duration.saturating_sub(Self::SHORTEST);
        Ok(picture_at(&tools.ffmpeg, &self.path, time.min(last), size)?)
    }

    pub fn save_video(&self, tools: &Tools, output: &Path) -> Result<(), EditError> {
        let encoder = VideoEncoder::WINDOWS
            .iter()
            .chain(VideoEncoder::MACOS)
            .copied()
            .find(|e| e.name() == tools.encoder)
            .ok_or(EditError::Unsupported)?;
        let settings = EncodeSettings {
            ffmpeg: tools.ffmpeg.clone(),
            encoder,
            bitrate_mbps: tools.bitrate_mbps,
            audio: AudioFormat {
                sample_rate: 48_000,
                channels: 2,
            },
        };
        create_folder(output)?;
        let crop = (!self.crop.whole()).then(|| self.crop.ratios());
        trim(&settings, &self.path, self.start..self.end, crop, output)?;
        Ok(())
    }

    pub fn gif_length(&self) -> Duration {
        self.end.saturating_sub(self.start).min(LONGEST)
    }

    pub fn save_gif(
        &self,
        tools: &Tools,
        choice: GifChoice,
        output: &Path,
    ) -> Result<GifReport, EditError> {
        let request = GifRequest {
            start: self.start,
            length: self.gif_length(),
            crop: (!self.crop.whole()).then(|| self.crop.ratios()),
            width: choice.size.width(),
            looping: choice.looping,
            quality: choice.quality,
            ..GifRequest::new(tools.ffmpeg.clone(), self.path.clone())
        };
        create_folder(output)?;
        Ok(animemoria_gif::export(&request, output)?)
    }
}

fn create_folder(output: &Path) -> Result<(), EditError> {
    if let Some(directory) = output.parent() {
        std::fs::create_dir_all(directory)?;
    }
    Ok(())
}
