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
    #[error("MP4 box exceeds the memory limit")]
    BoxTooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipInfo {
    pub start: Duration,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy)]
struct VideoClock {
    track: u32,
    timescale: u32,
}

type Mp4Box<'a> = (&'a [u8], &'a [u8]);

struct Fragment {
    start: Duration,
    end: Duration,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Segment {
    offset: Duration,
    width: u32,
    height: u32,
    init: Vec<u8>,
    clock: Option<VideoClock>,
    fragments: VecDeque<Fragment>,
}

pub struct FragmentRing {
    retain: Duration,
    max_bytes: usize,
    pending: Vec<u8>,
    open: Option<Fragment>,
    next: (Duration, u32, u32),
    segments: VecDeque<Segment>,
}

impl FragmentRing {
    pub fn new(retain: Duration, max_bytes: usize) -> Self {
        Self {
            retain,
            max_bytes,
            pending: Vec::new(),
            open: None,
            next: (Duration::ZERO, 0, 0),
            segments: VecDeque::new(),
        }
    }

    pub fn begin_segment(&mut self, offset: Duration, width: u32, height: u32) {
        self.pending.clear();
        self.open = None;
        self.next = (offset, width, height);
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<(), RingError> {
        self.pending.extend_from_slice(bytes);
        while let Some(length) = box_length(&self.pending)? {
            if length > self.max_bytes {
                return Err(RingError::BoxTooLarge);
            }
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
        self.segments.iter().map(|s| s.fragments.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn byte_len(&self) -> usize {
        self.fragments().map(|f| f.bytes.len()).sum()
    }

    pub fn newest_start(&self) -> Option<Duration> {
        self.fragments().next_back().map(|f| f.start)
    }

    pub fn covered_until(&self) -> Option<Duration> {
        self.fragments().next_back().map(|f| f.end)
    }

    pub fn write_range<W: Write>(
        &self,
        start: Duration,
        end: Duration,
        mut open: impl FnMut(ClipInfo) -> io::Result<W>,
    ) -> io::Result<()> {
        let mut following = self.fragments().skip(1).map(|f| f.start);
        for segment in &self.segments {
            let chosen: Vec<&Fragment> = segment
                .fragments
                .iter()
                .filter(|fragment| {
                    let until = following.next().unwrap_or(Duration::MAX);
                    fragment.start < end && until > start
                })
                .collect();
            let Some(first) = chosen.first() else {
                continue;
            };
            let mut output = open(ClipInfo {
                start: first.start,
                width: segment.width,
                height: segment.height,
            })?;
            output.write_all(&segment.init)?;
            for fragment in &chosen {
                output.write_all(&fragment.bytes)?;
            }
            output.flush()?;
        }
        Ok(())
    }

    pub fn write_tail<W: Write>(
        &self,
        length: Duration,
        open: impl FnMut(ClipInfo) -> io::Result<W>,
    ) -> io::Result<()> {
        let newest = self.newest_start().unwrap_or_default();
        self.write_range(newest.saturating_sub(length), Duration::MAX, open)
    }

    fn fragments(&self) -> impl DoubleEndedIterator<Item = &Fragment> {
        self.segments.iter().flat_map(|s| &s.fragments)
    }

    fn accept(&mut self, whole: Vec<u8>) -> Result<(), RingError> {
        if &whole[4..8] == b"ftyp" {
            let (offset, width, height) = self.next;
            self.open = None;
            self.segments.retain(|s| !s.fragments.is_empty());
            self.segments.push_back(Segment {
                offset,
                width,
                height,
                init: whole,
                ..Segment::default()
            });
            return Ok(());
        }
        let Some(segment) = self.segments.back_mut() else {
            return Err(RingError::NoVideoTrack);
        };
        match &whole[4..8] {
            b"moov" => {
                segment.clock = Some(video_clock(&whole)?);
                segment.init.extend_from_slice(&whole);
            }
            b"moof" => {
                let clock = segment.clock.ok_or(RingError::NoVideoTrack)?;
                let (start, length) = fragment_times(&whole, clock)?;
                self.open = Some(Fragment {
                    start: segment.offset + start,
                    end: segment.offset + start + length,
                    bytes: whole,
                });
            }
            b"mdat" => {
                let mut fragment = self.open.take().ok_or(RingError::MalformedBox)?;
                fragment.bytes.extend_from_slice(&whole);
                segment.fragments.push_back(fragment);
                self.evict();
            }
            _ => {}
        }
        Ok(())
    }

    fn evict(&mut self) {
        while self.expired() || self.byte_len() > self.max_bytes {
            let Some(oldest) = self.segments.front_mut() else {
                return;
            };
            oldest.fragments.pop_front();
            if oldest.fragments.is_empty() && self.segments.len() > 1 {
                self.segments.pop_front();
            }
        }
    }

    fn expired(&self) -> bool {
        let Some(newest) = self.newest_start() else {
            return false;
        };
        self.fragments()
            .nth(1)
            .is_some_and(|second| newest.saturating_sub(second.start) >= self.retain)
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

fn fragment_times(fragment: &[u8], clock: VideoClock) -> Result<(Duration, Duration), RingError> {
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
