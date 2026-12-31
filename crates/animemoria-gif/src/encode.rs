use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use gifski::progress::NoProgress;
use gifski::{Repeat, Settings};
use imgref::ImgVec;
use rgb::RGBA8;

use crate::frames::Frame;
use crate::{GifError, Looping};

const SHORTEST: Duration = Duration::from_millis(20);

pub(crate) fn gif(
    frames: Vec<Frame>,
    width: u32,
    height: u32,
    quality: u8,
    looping: Looping,
) -> Result<Vec<u8>, GifError> {
    let Some(last) = frames.last().map(|frame| frame.shown.max(SHORTEST)) else {
        return Err(GifError::Empty);
    };
    let repeat = match looping {
        Looping::Once => Repeat::Finite(0),
        Looping::Forever | Looping::PingPong => Repeat::Infinite,
    };
    let (collector, writer) = gifski::new(Settings {
        width: None,
        height: None,
        quality,
        fast: false,
        repeat,
    })?;
    thread::scope(|scope| {
        let added = scope.spawn(move || {
            let mut at = last;
            for (index, frame) in frames.into_iter().enumerate() {
                let pixels: Vec<RGBA8> = frame
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| RGBA8::new(p[0], p[1], p[2], p[3]))
                    .collect();
                let picture = ImgVec::new(pixels, width as usize, height as usize);
                collector.add_frame_rgba(index, picture, at.as_secs_f64())?;
                at += frame.shown;
            }
            Ok::<(), gifski::Error>(())
        });
        let mut data = Vec::new();
        let written = writer.write(&mut data, &mut NoProgress {});
        added.join().map_err(|_| gifski::Error::ThreadSend)??;
        written?;
        Ok(data)
    })
}

pub(crate) fn store(data: &[u8], output: &Path) -> Result<(), GifError> {
    let mut partial = output.as_os_str().to_owned();
    partial.push(".part");
    fs::write(&partial, data)?;
    fs::rename(&partial, output)?;
    Ok(())
}
