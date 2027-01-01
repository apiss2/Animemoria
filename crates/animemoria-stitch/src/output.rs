use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::{Canvas, StitchError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Canvas {
    pub fn write_png(&self, path: &Path, progress: impl FnMut(f32)) -> Result<(), StitchError> {
        let (width, height) = self.size();
        let whole = Region {
            x: 0,
            y: 0,
            width,
            height,
        };
        self.write_png_region(path, whole, progress)
    }

    pub fn write_png_region(
        &self,
        path: &Path,
        region: Region,
        mut progress: impl FnMut(f32),
    ) -> Result<(), StitchError> {
        let (width, height) = self.size();
        let inside = region.width > 0
            && region.height > 0
            && region.x.saturating_add(region.width) <= width
            && region.y.saturating_add(region.height) <= height;
        if !inside {
            return Err(StitchError::Output);
        }
        let mut partial = path.as_os_str().to_owned();
        partial.push(".part");
        self.encode(Path::new(&partial), region, &mut progress)
            .and_then(|()| std::fs::rename(&partial, path).map_err(|_| StitchError::Output))
    }

    fn encode(
        &self,
        path: &Path,
        region: Region,
        progress: &mut impl FnMut(f32),
    ) -> Result<(), StitchError> {
        const BAND: usize = 256;
        let Region {
            x,
            y,
            width,
            height,
        } = region;
        let file = File::create(path).map_err(|_| StitchError::Output)?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|_| StitchError::Output)?;
        let mut stream = writer.stream_writer().map_err(|_| StitchError::Output)?;
        for top in (0..height).step_by(BAND) {
            let rows = BAND.min(height - top);
            let band = self.render((x, y + top), (width, rows), 1);
            stream.write_all(&band).map_err(|_| StitchError::Output)?;
            progress((top + rows) as f32 / height as f32);
        }
        stream.finish().map_err(|_| StitchError::Output)
    }
}
