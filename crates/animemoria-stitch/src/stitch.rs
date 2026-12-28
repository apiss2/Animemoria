use std::ops::Range;

use thiserror::Error;

use crate::motion::Shift;
use crate::{compose, motion};

const FIXED_RANGE_MAX: u8 = 6;
const DUPLICATE_DIFFERENCE_MAX: f32 = 1.0;
const CONFIDENCE_MIN: f32 = 0.6;
const SPANS: [usize; 3] = [1, 2, 4];

#[derive(Debug, Error, Clone, Copy, PartialEq)]
pub enum StitchError {
    #[error("luma buffer length does not match a frame of at least 8x8")]
    InvalidFrame,
    #[error("frames differ in size")]
    SizeMismatch,
    #[error("fewer than two distinct frames")]
    NoMotion,
    #[error("motion between adjacent frames is unreliable (confidence {0})")]
    LowConfidence(f32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    width: usize,
    height: usize,
    luma: Vec<u8>,
}

impl Frame {
    pub fn new(width: usize, height: usize, luma: Vec<u8>) -> Result<Self, StitchError> {
        if width < 8 || height < 8 || luma.len() != width * height {
            return Err(StitchError::InvalidFrame);
        }
        Ok(Self {
            width,
            height,
            luma,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn luma(&self) -> &[u8] {
        &self.luma
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panorama {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
    pub covered: Vec<bool>,
}

struct Link {
    from: usize,
    to: usize,
    offset: (f32, f32),
    weight: f32,
}

pub fn stitch(frames: &[Frame]) -> Result<Panorama, StitchError> {
    let distinct = distinct(frames)?;
    if distinct.len() < 2 {
        return Err(StitchError::NoMotion);
    }
    let fixed = fixed_pixels(&distinct);
    let mut links = Vec::new();
    for span in SPANS {
        for from in 0..distinct.len().saturating_sub(span) {
            let to = from + span;
            let shift = motion::estimate(distinct[from], distinct[to], &fixed);
            let shift = if span == 1 {
                shift
            } else {
                unwrap(shift, &links, from..to, distinct[from])
            };
            let reliable = shift.confidence >= CONFIDENCE_MIN;
            if span == 1 && !reliable {
                return Err(StitchError::LowConfidence(shift.confidence));
            }
            if reliable {
                links.push(Link {
                    from,
                    to,
                    offset: (shift.dx, shift.dy),
                    weight: shift.confidence,
                });
            }
        }
    }
    let xs = solve(distinct.len(), &links, |link| link.offset.0);
    let ys = solve(distinct.len(), &links, |link| link.offset.1);
    let positions: Vec<_> = xs
        .into_iter()
        .zip(ys)
        .map(|(x, y)| (x.round() as i64, y.round() as i64))
        .collect();
    Ok(compose::median(&distinct, &positions, &fixed))
}

fn unwrap(shift: Shift, links: &[Link], span: Range<usize>, frame: &Frame) -> Shift {
    let chain = links
        .iter()
        .filter(|link| link.to == link.from + 1 && span.contains(&link.from));
    let (x, y) = chain.fold((0.0, 0.0), |sum, link| {
        (sum.0 + link.offset.0, sum.1 + link.offset.1)
    });
    let nearest = |value: f32, expected: f32, period: usize| {
        value + ((expected - value) / period as f32).round() * period as f32
    };
    Shift {
        dx: nearest(shift.dx, x, frame.width),
        dy: nearest(shift.dy, y, frame.height),
        ..shift
    }
}

fn distinct(frames: &[Frame]) -> Result<Vec<&Frame>, StitchError> {
    let mut kept: Vec<&Frame> = Vec::new();
    for frame in frames {
        let Some(previous) = kept.last() else {
            kept.push(frame);
            continue;
        };
        if (previous.width, previous.height) != (frame.width, frame.height) {
            return Err(StitchError::SizeMismatch);
        }
        let total: u64 = previous
            .luma
            .iter()
            .zip(&frame.luma)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        if total as f32 / frame.luma.len() as f32 > DUPLICATE_DIFFERENCE_MAX {
            kept.push(frame);
        }
    }
    Ok(kept)
}

fn fixed_pixels(frames: &[&Frame]) -> Vec<bool> {
    (0..frames[0].luma.len())
        .map(|at| {
            let values = frames.iter().map(|frame| frame.luma[at]);
            let low = values.clone().min().unwrap_or(0);
            let high = values.max().unwrap_or(0);
            high - low <= FIXED_RANGE_MAX
        })
        .collect()
}

fn solve(count: usize, links: &[Link], component: impl Fn(&Link) -> f32) -> Vec<f64> {
    let size = count - 1;
    let mut rows = vec![vec![0.0; size + 1]; size];
    for link in links {
        let weight = f64::from(link.weight);
        let offset = f64::from(component(link));
        for (node, sign) in [(link.from, -1.0), (link.to, 1.0)] {
            if node == 0 {
                continue;
            }
            let row = &mut rows[node - 1];
            for (other, other_sign) in [(link.from, -1.0), (link.to, 1.0)] {
                if other != 0 {
                    row[other - 1] += weight * sign * other_sign;
                }
            }
            row[size] += weight * sign * offset;
        }
    }
    for pivot in 0..size {
        let (done, rest) = rows.split_at_mut(pivot + 1);
        let source = &done[pivot];
        for row in rest {
            let factor = row[pivot] / source[pivot];
            for (value, base) in row.iter_mut().zip(source).skip(pivot) {
                *value -= factor * base;
            }
        }
    }
    let mut solution = vec![0.0; count];
    for row in (0..size).rev() {
        let known: f64 = (row + 1..size)
            .map(|column| rows[row][column] * solution[column + 1])
            .sum();
        solution[row + 1] = (rows[row][size] - known) / rows[row][row];
    }
    solution
}
