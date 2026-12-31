use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::Stdio;
use std::thread;
use std::time::Duration;

use animemoria_media::{AudioFormat, MatroskaWriter, PixelLayout, Track, VideoFormat, command};

use crate::frames::{DELAY_UNIT, Frame, delays};
use crate::{GifError, GifQuality, Looping};

pub(crate) fn gif(
    ffmpeg: &Path,
    frames: Vec<Frame>,
    (width, height): (u32, u32),
    quality: GifQuality,
    looping: Looping,
) -> Result<Vec<u8>, GifError> {
    let shown: Vec<Duration> = frames.iter().map(|frame| frame.shown).collect();
    let delays = delays(&shown);
    let Some(last) = delays.last() else {
        return Err(GifError::Empty);
    };
    let (colors, dither) = (quality.colors(), quality.dither());
    let filter = format!(
        "split[a][b];[a]palettegen=max_colors={colors}:stats_mode=diff[p];\
         [b][p]paletteuse=dither={dither}:diff_mode=rectangle"
    );
    let repeat = match looping {
        Looping::Once => "-1",
        Looping::Forever | Looping::PingPong => "0",
    };
    let mut child = command(ffmpeg)
        .args(["-f", "matroska", "-i", "pipe:0", "-map", "0:v:0"])
        .args(["-vf", &filter, "-fps_mode", "passthrough"])
        .args(["-enc_time_base", "1/100", "-f", "gif", "-loop", repeat])
        .args(["-final_delay", &last.to_string(), "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let Some(input) = child.stdin.take() else {
        return Err(GifError::Encode("no input".to_owned()));
    };
    let format = VideoFormat {
        width,
        height,
        layout: PixelLayout::Bgra,
    };
    let (fed, output) = thread::scope(|scope| {
        let feeding = scope.spawn(|| feed(BufWriter::new(input), format, frames, &delays));
        let output = child.wait_with_output();
        (feeding.join(), output)
    });
    let output = output?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(GifError::Encode(errors));
    }
    fed.map_err(|_| GifError::Encode("input stopped".to_owned()))??;
    Ok(output.stdout)
}

fn feed(
    input: impl Write,
    format: VideoFormat,
    frames: Vec<Frame>,
    delays: &[u16],
) -> io::Result<()> {
    const NO_SOUND: AudioFormat = AudioFormat {
        sample_rate: 48_000,
        channels: 1,
    };
    let mut writer = MatroskaWriter::new(input, format, NO_SOUND)?;
    let mut at = Duration::ZERO;
    for (mut frame, delay) in frames.into_iter().zip(delays) {
        for pixel in frame.rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        writer.write(Track::Video, at, &frame.rgba)?;
        at += DELAY_UNIT * u32::from(*delay);
    }
    Ok(())
}

pub(crate) fn store(data: &[u8], output: &Path) -> Result<(), GifError> {
    let mut partial = output.as_os_str().to_owned();
    partial.push(".part");
    fs::write(&partial, data)?;
    fs::rename(&partial, output)?;
    Ok(())
}
