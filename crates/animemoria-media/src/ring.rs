use std::collections::VecDeque;
use std::io::{self, Write};
use std::time::Duration;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RingError {
    #[error("malformed MP4 box")]
    MalformedBox,
    #[error("movie header has no video track")]
    NoVideoTrack,
    #[error("fragment has no video timestamp")]
    NoTimestamp,
}

#[derive(Clone, Copy)]
struct VideoClock {
    track: u32,
    timescale: u32,
}

type Mp4Box<'a> = (&'a [u8], &'a [u8]);

struct Fragment {
    start: Duration,
    bytes: Vec<u8>,
}

pub struct FragmentRing {
    retain: Duration,
    pending: Vec<u8>,
    init: Vec<u8>,
    clock: Option<VideoClock>,
    open: Option<Fragment>,
    fragments: VecDeque<Fragment>,
}

impl FragmentRing {
    pub fn new(retain: Duration) -> Self {
        Self {
            retain,
            pending: Vec::new(),
            init: Vec::new(),
            clock: None,
            open: None,
            fragments: VecDeque::new(),
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<(), RingError> {
        self.pending.extend_from_slice(bytes);
        while let Some(length) = box_length(&self.pending)? {
            if self.pending.len() < length {
                break;
            }
            let rest = self.pending.split_off(length);
            let whole = std::mem::replace(&mut self.pending, rest);
            self.accept(whole)?;
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.fragments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fragments.is_empty()
    }

    pub fn byte_len(&self) -> usize {
        self.fragments.iter().map(|f| f.bytes.len()).sum()
    }

    pub fn write_to(&self, mut output: impl Write) -> io::Result<()> {
        output.write_all(&self.init)?;
        for fragment in &self.fragments {
            output.write_all(&fragment.bytes)?;
        }
        output.flush()
    }

    fn accept(&mut self, whole: Vec<u8>) -> Result<(), RingError> {
        match &whole[4..8] {
            b"ftyp" => self.init = whole,
            b"moov" => {
                self.clock = Some(video_clock(&whole)?);
                self.init.extend_from_slice(&whole);
            }
            b"moof" => {
                let clock = self.clock.ok_or(RingError::NoVideoTrack)?;
                self.open = Some(Fragment {
                    start: fragment_start(&whole, clock)?,
                    bytes: whole,
                });
            }
            b"mdat" => {
                let mut fragment = self.open.take().ok_or(RingError::MalformedBox)?;
                fragment.bytes.extend_from_slice(&whole);
                self.fragments.push_back(fragment);
                self.evict();
            }
            _ => {}
        }
        Ok(())
    }

    fn evict(&mut self) {
        let Some(newest) = self.fragments.back().map(|f| f.start) else {
            return;
        };
        while self
            .fragments
            .get(1)
            .is_some_and(|second| newest.saturating_sub(second.start) >= self.retain)
        {
            self.fragments.pop_front();
        }
    }
}

fn number(bytes: &[u8], at: usize, width: usize) -> Result<u64, RingError> {
    let slice = bytes.get(at..at + width).ok_or(RingError::MalformedBox)?;
    Ok(slice.iter().fold(0, |value, &b| value << 8 | u64::from(b)))
}

fn box_length(bytes: &[u8]) -> Result<Option<usize>, RingError> {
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

fn video_clock(movie: &[u8]) -> Result<VideoClock, RingError> {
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

fn fragment_start(fragment: &[u8], clock: VideoClock) -> Result<Duration, RingError> {
    for (name, track) in children(&fragment[8..])? {
        if name != b"traf" {
            continue;
        }
        let header = child(track, b"tfhd")?.ok_or(RingError::MalformedBox)?;
        if number(header, 4, 4)? != u64::from(clock.track) {
            continue;
        }
        let decode = child(track, b"tfdt")?.ok_or(RingError::NoTimestamp)?;
        let width = if decode.first() == Some(&1) { 8 } else { 4 };
        let ticks = number(decode, 4, width)?;
        return Ok(Duration::from_secs_f64(
            ticks as f64 / f64::from(clock.timescale),
        ));
    }
    Err(RingError::NoTimestamp)
}
