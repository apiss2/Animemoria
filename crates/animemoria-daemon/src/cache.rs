use std::io;
use std::path::Path;
use std::time::Duration;

use animemoria_core::PixelRect;
use animemoria_media::RawFrame;
use serde::Serialize;

#[derive(Serialize)]
struct Manifest {
    region: [u32; 4],
    selected: usize,
    frames: Vec<Entry>,
}

#[derive(Serialize)]
struct Entry {
    file: String,
    width: u32,
    height: u32,
    offset_micros: i64,
}

pub(crate) fn write(
    directory: &Path,
    frames: &[RawFrame],
    selected: Duration,
    region: PixelRect,
) -> io::Result<u64> {
    std::fs::create_dir_all(directory)?;
    let mut bytes = 0;
    let mut entries = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let file = format!("{index}.nv12");
        std::fs::write(directory.join(&file), &frame.pixels)?;
        bytes += frame.pixels.len() as u64;
        entries.push(Entry {
            file,
            width: frame.width,
            height: frame.height,
            offset_micros: frame.at.as_micros() as i64 - selected.as_micros() as i64,
        });
    }
    let manifest = Manifest {
        region: [region.x, region.y, region.width, region.height],
        selected: entries
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.offset_micros.unsigned_abs())
            .map_or(0, |(index, _)| index),
        frames: entries,
    };
    let text = serde_json::to_vec(&manifest)?;
    std::fs::write(directory.join("candidates.json"), &text)?;
    Ok(bytes + text.len() as u64)
}
