use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use crate::PixelLayout;

#[derive(Debug, Clone)]
pub struct RawFrame {
    pub at: Duration,
    pub width: u32,
    pub height: u32,
    pub layout: PixelLayout,
    pub pixels: Arc<[u8]>,
}

impl RawFrame {
    fn pixel_count(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn same_shape(&self, other: &Self) -> bool {
        (self.width, self.height, self.layout) == (other.width, other.height, other.layout)
            && self.pixels.len() == other.pixels.len()
    }

    fn planes(&self) -> (&[u8], &[u8]) {
        let luma = match self.layout {
            PixelLayout::Bgra => self.pixels.len(),
            PixelLayout::Nv12 => usize::try_from(self.pixel_count()).unwrap_or(usize::MAX),
        };
        self.pixels.split_at(luma.min(self.pixels.len()))
    }

    fn looks_like(&self, other: &Self) -> bool {
        let ((luma, chroma), (other_luma, other_chroma)) = (self.planes(), other.planes());
        self.same_shape(other) && similar(luma, other_luma) && similar(chroma, other_chroma)
    }
}

fn similar(a: &[u8], b: &[u8]) -> bool {
    const SAMPLE_POINTS: usize = 320 * 180;
    const SAMPLE_TOLERANCE: u8 = 8;
    const CHANGED_PER_MILLE: usize = 1;
    let step = (a.len() / SAMPLE_POINTS).max(1) | 1;
    let samples = a.iter().zip(b).step_by(step);
    let total = samples.len();
    let changed = samples
        .filter(|(a, b)| a.abs_diff(**b) > SAMPLE_TOLERANCE)
        .count();
    changed * 1000 <= total * CHANGED_PER_MILLE
}

#[derive(Default)]
pub struct RawFrameRing {
    frames: VecDeque<RawFrame>,
    bytes: usize,
}

impl RawFrameRing {
    const SIMILAR_WINDOW: Duration = Duration::from_millis(500);
    const MAX_CANDIDATES: usize = 15;

    fn limits(pixels: u64) -> (Duration, usize) {
        const LARGE_FRAME_PIXELS: u64 = 2560 * 1600;
        const RETAIN: Duration = Duration::from_secs(1);
        const RETAIN_LARGE: Duration = Duration::from_millis(500);
        const MAX_BYTES: usize = 200_000_000;
        const MAX_BYTES_LARGE: usize = 400_000_000;
        const FULL_HD_PIXELS: u64 = 1920 * 1200;
        let retain = if pixels > LARGE_FRAME_PIXELS {
            RETAIN_LARGE
        } else {
            RETAIN
        };
        let max_bytes = if pixels > FULL_HD_PIXELS {
            MAX_BYTES_LARGE
        } else {
            MAX_BYTES
        };
        (retain, max_bytes)
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, frame: RawFrame) {
        let repeated = self.frames.back().is_some_and(|last| {
            frame.at < last.at || (frame.same_shape(last) && frame.pixels == last.pixels)
        });
        if repeated {
            return;
        }
        let (retain, max_bytes) = Self::limits(frame.pixel_count());
        let oldest = frame.at.saturating_sub(retain);
        self.bytes += frame.pixels.len();
        self.frames.push_back(frame);
        while self.frames.len() > 1
            && (self.bytes > max_bytes || self.frames.get(1).is_some_and(|f| f.at <= oldest))
        {
            let dropped = self.frames.pop_front();
            self.bytes -= dropped.map_or(0, |f| f.pixels.len());
        }
    }

    pub fn byte_len(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn select(&self, pressed: Duration, delay: Duration) -> Option<&RawFrame> {
        let shown = pressed.saturating_sub(delay);
        self.frames.get(self.shown_at(shown))
    }

    pub fn candidates(&self, selected: Duration) -> Vec<&RawFrame> {
        let first = self.shown_at(selected.saturating_sub(RawFrameRing::SIMILAR_WINDOW));
        let until = selected + RawFrameRing::SIMILAR_WINDOW;
        let mut unique: Vec<&RawFrame> = Vec::new();
        for frame in self.frames.range(first..).take_while(|f| f.at <= until) {
            match unique.last() {
                Some(last) if last.looks_like(frame) => {}
                _ => unique.push(frame),
            }
        }
        nearest(unique, selected)
    }

    fn shown_at(&self, at: Duration) -> usize {
        self.frames
            .partition_point(|frame| frame.at <= at)
            .saturating_sub(1)
    }
}

fn nearest(mut frames: Vec<&RawFrame>, selected: Duration) -> Vec<&RawFrame> {
    let distance = |frame: &&RawFrame| frame.at.abs_diff(selected);
    while frames.len() > RawFrameRing::MAX_CANDIDATES {
        let ends = [frames.first(), frames.last()].map(|end| end.map(distance));
        if ends[0] > ends[1] {
            frames.remove(0);
        } else {
            frames.pop();
        }
    }
    frames
}
