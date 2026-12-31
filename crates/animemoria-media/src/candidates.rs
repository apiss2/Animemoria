use std::io;
use std::path::Path;
use std::time::Duration;

use animemoria_core::PixelRect;
use serde::{Deserialize, Serialize};

use crate::{PixelLayout, RawFrame};

#[derive(Debug, Clone)]
pub struct Candidates {
    pub region: PixelRect,
    pub selected: usize,
    pub frames: Vec<Candidate>,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub offset_micros: i64,
    pub picture: RawFrame,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    region: [u32; 4],
    selected: usize,
    frames: Vec<Entry>,
}

impl Manifest {
    const FILE: &str = "candidates.json";
}

#[derive(Serialize, Deserialize)]
struct Entry {
    file: String,
    width: u32,
    height: u32,
    offset_micros: i64,
}

pub fn write_candidates(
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
    std::fs::write(directory.join(Manifest::FILE), &text)?;
    Ok(bytes + text.len() as u64)
}

pub fn read_candidates(directory: &Path) -> io::Result<Candidates> {
    let manifest: Manifest =
        serde_json::from_slice(&std::fs::read(directory.join(Manifest::FILE))?)?;
    if manifest.selected >= manifest.frames.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let frames = manifest
        .frames
        .into_iter()
        .map(|entry| {
            let pixels = std::fs::read(directory.join(&entry.file))?;
            Ok(Candidate {
                offset_micros: entry.offset_micros,
                picture: RawFrame {
                    at: Duration::ZERO,
                    width: entry.width,
                    height: entry.height,
                    layout: PixelLayout::Nv12,
                    pixels: pixels.into(),
                },
            })
        })
        .collect::<io::Result<_>>()?;
    let [x, y, width, height] = manifest.region;
    Ok(Candidates {
        region: PixelRect {
            x,
            y,
            width,
            height,
        },
        selected: manifest.selected,
        frames,
    })
}
