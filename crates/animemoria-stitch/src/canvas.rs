use rayon::prelude::*;

use crate::frame::same_size;
use crate::sample::{Axis, Layer, Sample};
use crate::seam::{self, Blend, Cut};
use crate::{Frame, Placement, StitchError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Background,
    Seam,
}

pub struct Canvas {
    frames: Vec<Frame>,
    fixed: Vec<bool>,
    layers: Vec<Layer>,
    width: usize,
    height: usize,
    sideways: bool,
    cuts: Vec<Cut>,
    base: Option<usize>,
}

impl Canvas {
    pub fn new(
        frames: &[Frame],
        fixed: &[bool],
        placements: &[Placement],
        mode: &Mode,
    ) -> Result<Self, StitchError> {
        const LARGEST_SIDE: usize = 60_000;
        same_size(frames)?;
        let valid = !placements.is_empty()
            && placements
                .iter()
                .all(|p| p.frame < frames.len() && p.x.is_finite() && p.y.is_finite())
            && fixed.len() == frames[0].width() * frames[0].height();
        if !valid {
            return Err(StitchError::NothingPlaced);
        }
        let (left, right) = span(placements.iter().map(|p| p.x));
        let (top, bottom) = span(placements.iter().map(|p| p.y));
        let (across, down) = (frames[0].width(), frames[0].height());
        let width = (right - left).round() as usize + across;
        let height = (bottom - top).round() as usize + down;
        if width > LARGEST_SIDE || height > LARGEST_SIDE {
            return Err(StitchError::NothingPlaced);
        }
        let layers = placements
            .iter()
            .map(|p| Layer {
                frame: p.frame,
                across: Axis::new(p.x - left, across),
                down: Axis::new(p.y - top, down),
            })
            .collect();
        let mut canvas = Self {
            frames: frames.to_vec(),
            fixed: fixed.to_vec(),
            layers,
            width,
            height,
            sideways: right - left >= bottom - top,
            cuts: Vec::new(),
            base: None,
        };
        match mode {
            Mode::Background => {}
            Mode::Seam => canvas.cut_seams(),
        }
        Ok(canvas)
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn sample(&self, layer: &Layer, x: i64, y: i64) -> Option<Sample> {
        layer.sample(&self.frames[layer.frame], &self.fixed, x, y)
    }

    fn corner(layer: &Layer) -> (i64, i64) {
        (layer.across.start(), layer.down.start())
    }

    fn median(&self, x: i64, y: i64, scratch: &mut Vec<Sample>) -> Option<[u8; 3]> {
        scratch.clear();
        scratch.extend(self.layers.iter().filter_map(|l| self.sample(l, x, y)));
        if scratch.iter().any(|s| !s.fixed) {
            scratch.retain(|s| !s.fixed);
        }
        (!scratch.is_empty()).then(|| {
            std::array::from_fn(|channel| {
                let middle = scratch.len() / 2;
                scratch
                    .select_nth_unstable_by_key(middle, |sample| sample.color[channel])
                    .1
                    .color[channel]
            })
        })
    }

    fn axis(&self, x: i64, y: i64) -> (i64, i64) {
        if self.sideways { (x, y) } else { (y, x) }
    }

    fn cut_seams(&mut self) {
        let mut order: Vec<(usize, i64)> = self
            .layers
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                let (x, y) = Self::corner(layer);
                (index, self.axis(x, y).0)
            })
            .collect();
        order.sort_by_key(|(index, along)| (*along, *index));
        let (width, height) = (self.frames[0].width(), self.frames[0].height());
        let length = if self.sideways { width } else { height };
        let keys = seam::keys(&order, length);
        self.base = keys.first().copied();
        let cuts = keys
            .par_windows(2)
            .map(|pair| self.cut_between(pair[0], pair[1]))
            .collect();
        self.cuts = cuts;
    }

    fn cut_between(&self, before: usize, after: usize) -> Cut {
        let (old, new) = (self.layers[before], self.layers[after]);
        let frame = &self.frames[0];
        let (long, across) = self.axis(frame.width() as i64, frame.height() as i64);
        let (old_left, old_top) = Self::corner(&old);
        let (left, top) = Self::corner(&new);
        let (old_along, old_cross) = self.axis(old_left, old_top);
        let (along, cross) = self.axis(left, top);
        let first = cross.max(old_cross);
        let last = (cross + across).min(old_cross + across);
        let (from, to) = (along, (old_along + long).min(along + long));
        if first >= last || from >= to {
            return Cut {
                layer: after,
                first: cross,
                at: vec![along; across as usize],
            };
        }
        let breadth = (to - from) as usize;
        let cost = |line: i64, step: usize| {
            let (x, y) = self.axis(from + step as i64, line);
            match (self.sample(&old, x, y), self.sample(&new, x, y)) {
                (Some(a), Some(b)) if !a.fixed && !b.fixed => (0..3)
                    .map(|c| u32::from(a.color[c].abs_diff(b.color[c])))
                    .sum(),
                _ => 765,
            }
        };
        let mut total: Vec<u32> = (0..breadth).map(|step| cost(first, step)).collect();
        let mut came = Vec::new();
        for line in first + 1..last {
            let previous: Vec<usize> = (0..breadth)
                .map(|step| {
                    let near = step.saturating_sub(1)..=(step + 1).min(breadth - 1);
                    near.min_by_key(|i| (total[*i], i.abs_diff(step)))
                        .unwrap_or(step)
                })
                .collect();
            total = (0..breadth)
                .map(|step| total[previous[step]] + cost(line, step))
                .collect();
            came.push(previous);
        }
        let middle = breadth / 2;
        let mut step = (0..breadth)
            .min_by_key(|i| (total[*i], i.abs_diff(middle)))
            .unwrap_or(middle);
        let mut at = vec![from + step as i64];
        for previous in came.iter().rev() {
            step = previous[step];
            at.push(from + step as i64);
        }
        at.reverse();
        Cut {
            layer: after,
            first,
            at,
        }
    }

    fn seamed(&self, x: i64, y: i64) -> Option<[u8; 3]> {
        let base = self.base?;
        let (along, cross) = self.axis(x, y);
        let mut blend = Blend::default();
        let newest_first = self
            .cuts
            .iter()
            .rev()
            .map(|cut| (cut.layer, cut.weight(along, cross)))
            .chain([(base, 1.0)]);
        for (layer, weight) in newest_first {
            if weight <= 0.0 {
                continue;
            }
            let found = self.sample(&self.layers[layer], x, y);
            if let Some(sample) = found.filter(|s| !s.fixed) {
                blend.under(sample, weight);
            }
            if blend.full() {
                break;
            }
        }
        blend.color()
    }

    fn pixel(&self, x: i64, y: i64, scratch: &mut Vec<Sample>) -> Option<[u8; 3]> {
        self.seamed(x, y).or_else(|| self.median(x, y, scratch))
    }

    fn block(&self, x: i64, y: i64, step: usize, scratch: &mut Vec<Sample>) -> [u8; 4] {
        const SAMPLES: usize = 4;
        let count = step.min(SAMPLES);
        let offset = |i: usize| (i * step / count) as i64;
        let (mut total, mut covered) = ([0_u32; 3], 0);
        for row in 0..count {
            for column in 0..count {
                let at = (x + offset(column), y + offset(row));
                let Some(color) = self.pixel(at.0, at.1, scratch) else {
                    continue;
                };
                for (sum, value) in total.iter_mut().zip(color) {
                    *sum += u32::from(value);
                }
                covered += 1;
            }
        }
        if covered == 0 {
            return [0; 4];
        }
        let [r, g, b] = total.map(|sum| ((sum + covered / 2) / covered) as u8);
        [r, g, b, 255]
    }

    pub fn render(
        &self,
        (x, y): (usize, usize),
        (width, height): (usize, usize),
        step: usize,
    ) -> Vec<u8> {
        let step = step.max(1);
        let mut rgba = vec![0; width * height * 4];
        rgba.par_chunks_mut(width.max(1) * 4)
            .enumerate()
            .for_each_init(Vec::new, |scratch, (row, pixels)| {
                for (column, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let at = ((x + column * step) as i64, (y + row * step) as i64);
                    *pixel = self.block(at.0, at.1, step, scratch);
                }
            });
        rgba
    }
}

fn span(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(low, high), value| {
        (low.min(value), high.max(value))
    })
}
