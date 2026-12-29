use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

const LARGE_FRAME_PIXELS: u64 = 2560 * 1600;
const RETAIN: Duration = Duration::from_secs(1);
const RETAIN_LARGE: Duration = Duration::from_millis(500);
const SIMILAR_WINDOW: Duration = Duration::from_millis(500);
const MAX_CANDIDATES: usize = 15;
const SAMPLE_POINTS: usize = 320 * 180;
const SAMPLE_TOLERANCE: u8 = 8;
const CHANGED_PER_MILLE: usize = 1;

#[derive(Debug, Clone)]
pub struct RawFrame {
    pub at: Duration,
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<[u8]>,
}

impl RawFrame {
    fn looks_like(&self, other: &Self) -> bool {
        if (self.width, self.height) != (other.width, other.height)
            || self.pixels.len() != other.pixels.len()
        {
            return false;
        }
        let step = (self.pixels.len() / SAMPLE_POINTS).max(1) | 1;
        let samples = self.pixels.iter().zip(other.pixels.iter()).step_by(step);
        let total = samples.len();
        let changed = samples
            .filter(|(a, b)| a.abs_diff(**b) > SAMPLE_TOLERANCE)
            .count();
        changed * 1000 <= total * CHANGED_PER_MILLE
    }
}

#[derive(Default)]
pub struct RawFrameRing {
    frames: VecDeque<RawFrame>,
}

impl RawFrameRing {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, frame: RawFrame) {
        if self.frames.back().is_some_and(|last| frame.at < last.at) {
            return;
        }
        let pixels = u64::from(frame.width) * u64::from(frame.height);
        let retain = if pixels > LARGE_FRAME_PIXELS {
            RETAIN_LARGE
        } else {
            RETAIN
        };
        let oldest = frame.at.saturating_sub(retain);
        self.frames.push_back(frame);
        while self.frames.get(1).is_some_and(|second| second.at <= oldest) {
            self.frames.pop_front();
        }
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
        let first = self.shown_at(selected.saturating_sub(SIMILAR_WINDOW));
        let until = selected + SIMILAR_WINDOW;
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
    while frames.len() > MAX_CANDIDATES {
        let ends = [frames.first(), frames.last()].map(|end| end.map(distance));
        if ends[0] > ends[1] {
            frames.remove(0);
        } else {
            frames.pop();
        }
    }
    frames
}
