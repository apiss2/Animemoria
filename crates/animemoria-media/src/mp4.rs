use std::time::Duration;

use crate::RingError;

#[derive(Clone, Copy)]
pub(crate) struct VideoClock {
    track: u32,
    timescale: u32,
}

type Mp4Box<'a> = (&'a [u8], &'a [u8]);

fn number(bytes: &[u8], at: usize, width: usize) -> Result<u64, RingError> {
    let slice = bytes.get(at..at + width).ok_or(RingError::MalformedBox)?;
    Ok(slice.iter().fold(0, |value, &b| value << 8 | u64::from(b)))
}

pub(crate) fn box_length(bytes: &[u8]) -> Result<Option<usize>, RingError> {
    if bytes.len() < 8 {
        return Ok(None);
    }
    let (length, header) = match number(bytes, 0, 4)? {
        1 if bytes.len() < 16 => return Ok(None),
        1 => (number(bytes, 8, 8)?, 16),
        short => (short, 8),
    };
    if length < header {
        return Err(RingError::MalformedBox);
    }
    usize::try_from(length)
        .map(Some)
        .map_err(|_| RingError::MalformedBox)
}

fn children(parent: &[u8]) -> Result<Vec<Mp4Box<'_>>, RingError> {
    let mut rest = parent;
    let mut found = Vec::new();
    while !rest.is_empty() {
        let length = box_length(rest)?
            .filter(|&length| length <= rest.len())
            .ok_or(RingError::MalformedBox)?;
        let header = if number(rest, 0, 4)? == 1 { 16 } else { 8 };
        found.push((&rest[4..8], &rest[header..length]));
        rest = &rest[length..];
    }
    Ok(found)
}

fn child<'a>(parent: &'a [u8], name: &[u8]) -> Result<Option<&'a [u8]>, RingError> {
    Ok(children(parent)?
        .into_iter()
        .find(|(found, _)| *found == name)
        .map(|(_, body)| body))
}

pub(crate) fn video_clock(movie: &[u8]) -> Result<VideoClock, RingError> {
    for (name, track) in children(&movie[8..])? {
        if name != b"trak" {
            continue;
        }
        let header = child(track, b"tkhd")?.ok_or(RingError::MalformedBox)?;
        let media = child(track, b"mdia")?.ok_or(RingError::MalformedBox)?;
        let handler = child(media, b"hdlr")?.ok_or(RingError::MalformedBox)?;
        if handler.get(8..12) != Some(b"vide") {
            continue;
        }
        let media_header = child(media, b"mdhd")?.ok_or(RingError::MalformedBox)?;
        let id_at = if header.first() == Some(&1) { 20 } else { 12 };
        let scale_at = if media_header.first() == Some(&1) {
            20
        } else {
            12
        };
        let timescale = number(media_header, scale_at, 4)? as u32;
        if timescale == 0 {
            return Err(RingError::MalformedBox);
        }
        return Ok(VideoClock {
            track: number(header, id_at, 4)? as u32,
            timescale,
        });
    }
    Err(RingError::NoVideoTrack)
}

pub(crate) fn fragment_times(
    fragment: &[u8],
    clock: VideoClock,
) -> Result<(Duration, Duration), RingError> {
    let (header, track) = video_traf(fragment, clock.track)?;
    let decode = child(track, b"tfdt")?.ok_or(RingError::NoTimestamp)?;
    let width = if decode.first() == Some(&1) { 8 } else { 4 };
    let start = number(decode, 4, width)?;
    let default = default_duration(header)?;
    let mut length = 0;
    for (name, run) in children(track)? {
        if name == b"trun" {
            length += run_duration(run, default)?;
        }
    }
    let seconds = |ticks: u64| Duration::from_secs_f64(ticks as f64 / f64::from(clock.timescale));
    Ok((seconds(start), seconds(length)))
}

fn video_traf(fragment: &[u8], wanted: u32) -> Result<(&[u8], &[u8]), RingError> {
    for (name, track) in children(&fragment[8..])? {
        if name != b"traf" {
            continue;
        }
        let header = child(track, b"tfhd")?.ok_or(RingError::MalformedBox)?;
        if number(header, 4, 4)? == u64::from(wanted) {
            return Ok((header, track));
        }
    }
    Err(RingError::NoTimestamp)
}

fn default_duration(header: &[u8]) -> Result<u64, RingError> {
    let flags = number(header, 0, 4)?;
    if flags & 0x08 == 0 {
        return Ok(0);
    }
    let base = if flags & 0x01 != 0 { 8 } else { 0 };
    let description = if flags & 0x02 != 0 { 4 } else { 0 };
    number(header, 8 + base + description, 4)
}

fn run_duration(run: &[u8], default: u64) -> Result<u64, RingError> {
    let flags = number(run, 0, 4)?;
    let count = number(run, 4, 4)?;
    if flags & 0x100 == 0 {
        return Ok(count * default);
    }
    let fields = [0x100, 0x200, 0x400, 0x800];
    let stride = fields.into_iter().filter(|f| flags & f != 0).count() * 4;
    let skipped = [0x01, 0x04].into_iter().filter(|f| flags & f != 0).count() * 4;
    let entries = run.get(8 + skipped..).ok_or(RingError::MalformedBox)?;
    let count = usize::try_from(count).map_err(|_| RingError::MalformedBox)?;
    if entries.len() / stride < count {
        return Err(RingError::MalformedBox);
    }
    entries
        .chunks_exact(stride)
        .take(count)
        .try_fold(0, |total, entry| Ok(total + number(entry, 0, 4)?))
}
