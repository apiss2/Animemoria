use std::collections::VecDeque;
use std::io::{self, Write};
use std::time::Duration;

use crate::CropRatio;
use crate::mp4::{VideoClock, box_length, fragment_times, video_clock};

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipInfo {
    pub start: Duration,
    pub width: u32,
    pub height: u32,
    pub crop: Option<CropRatio>,
}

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
    crop: Option<CropRatio>,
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
    crop: Option<CropRatio>,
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
            crop: None,
            segments: VecDeque::new(),
        }
    }

    pub fn begin_segment(&mut self, offset: Duration, width: u32, height: u32) {
        self.pending.clear();
        self.open = None;
        self.next = (offset, width, height);
        self.crop = None;
    }

    pub fn reframe(&mut self, crop: Option<CropRatio>) {
        self.crop = crop;
        let offset = self.next.0;
        if let Some(segment) = self.segments.back_mut().filter(|s| s.offset == offset) {
            segment.crop = crop;
        }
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
                crop: segment.crop,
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
                crop: self.crop,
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
