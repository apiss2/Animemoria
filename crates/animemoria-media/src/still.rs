use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

use animemoria_core::PixelRect;

use crate::{MediaError, PixelLayout, RawFrame};

pub fn write_png(rgb: &[u8], width: u32, height: u32, path: &Path) -> Result<(), MediaError> {
    let mut staged = path.as_os_str().to_owned();
    staged.push(".part");
    let written = encode(rgb, width, height, Path::new(&staged))
        .and_then(|()| fs::rename(&staged, path).map_err(MediaError::from));
    if written.is_err() {
        fs::remove_file(&staged).ok();
    }
    written
}

pub fn rgb(frame: &RawFrame, region: PixelRect) -> Result<Vec<u8>, MediaError> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let complete = frame.layout == PixelLayout::Nv12
        && width % 2 == 0
        && height % 2 == 0
        && frame.pixels.len() == width * height * 3 / 2;
    if !complete {
        return Err(MediaError::InvalidFrame);
    }
    let inside = |start: u32, length: u32, limit: u32| {
        length > 0 && u64::from(start) + u64::from(length) <= u64::from(limit)
    };
    if !inside(region.x, region.width, frame.width)
        || !inside(region.y, region.height, frame.height)
    {
        return Err(MediaError::InvalidCrop);
    }
    let (luma, chroma) = frame.pixels.split_at(width * height);
    let columns = region.x as usize..(region.x + region.width) as usize;
    let mut rgb = Vec::with_capacity(region.width as usize * region.height as usize * 3);
    for row in region.y as usize..(region.y + region.height) as usize {
        let lumas = &luma[row * width..][..width];
        let chromas = &chroma[row / 2 * width..][..width];
        for column in columns.clone() {
            let pair = column & !1;
            rgb.extend(pixel(lumas[column], chromas[pair], chromas[pair + 1]));
        }
    }
    Ok(rgb)
}

fn pixel(y: u8, u: u8, v: u8) -> [u8; 3] {
    const HALF: i32 = 1 << 15;
    const LUMA: i32 = 76_309;
    const RED_V: i32 = 117_489;
    const GREEN_U: i32 = 13_975;
    const GREEN_V: i32 = 34_925;
    const BLUE_U: i32 = 138_438;
    let y = (i32::from(y) - 16) * LUMA + HALF;
    let (u, v) = (i32::from(u) - 128, i32::from(v) - 128);
    let level = |value: i32| (value >> 16).clamp(0, 255) as u8;
    [
        level(y + RED_V * v),
        level(y - GREEN_U * u - GREEN_V * v),
        level(y + BLUE_U * u),
    ]
}

fn encode(rgb: &[u8], width: u32, height: u32, path: &Path) -> Result<(), MediaError> {
    let output = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(output, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgb)?;
    writer.finish()?;
    Ok(())
}
