use rayon::prelude::*;

use crate::frame::same_size;
use crate::mask::grown;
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
        let keys = seam::keys(&order, length, |a, b| self.difference(a, b));
        self.base = keys.first().copied();
        let place = |key: usize| order.iter().position(|(index, _)| *index == key);
        let cuts = keys
            .par_windows(2)
            .map(|pair| {
                let from = place(pair[0]).unwrap_or_default();
                let to = place(pair[1]).unwrap_or(from);
                let between: Vec<usize> = order[from..=to].iter().map(|key| key.0).collect();
                self.cut_between(&between)
            })
            .collect();
        self.cuts = cuts;
    }

    fn difference(&self, a: usize, b: usize) -> u64 {
        const SPACING: usize = 4;
        let (first, second) = (self.layers[a], self.layers[b]);
        let (left, top) = Self::corner(&second);
        let (width, height) = (self.frames[0].width(), self.frames[0].height());
        let (mut total, mut count) = (0, 0);
        for y in (top..top + height as i64).step_by(SPACING) {
            for x in (left..left + width as i64).step_by(SPACING) {
                let pair = (self.sample(&first, x, y), self.sample(&second, x, y));
                if let (Some(a), Some(b)) = pair
                    && !a.fixed
                    && !b.fixed
                {
                    total += u64::from(distance(a.color, b.color));
                    count += 1;
                }
            }
        }
        (total * 16).checked_div(count).unwrap_or(u64::MAX)
    }

    fn moving(&self, between: &[usize], x: i64, y: i64) -> bool {
        const MOTION_MIN: u32 = 150;
        const LOOKS: usize = 5;
        let (mut low, mut high) = ([u8::MAX; 3], [u8::MIN; 3]);
        let last = between.len() - 1;
        for look in 0..LOOKS {
            let layer = &self.layers[between[look * last / (LOOKS - 1)]];
            let Some(sample) = self.sample(layer, x, y).filter(|s| !s.fixed) else {
                continue;
            };
            for channel in 0..3 {
                low[channel] = low[channel].min(sample.color[channel]);
                high[channel] = high[channel].max(sample.color[channel]);
            }
        }
        let spread: u32 = (0..3)
            .map(|c| u32::from(high[c].saturating_sub(low[c])))
            .sum();
        spread > MOTION_MIN
    }

    fn cut_between(&self, between: &[usize]) -> Cut {
        const MARGIN: usize = 8;
        const MOTION_COST: u32 = 765;
        let (before, after) = (between[0], between[between.len() - 1]);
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
        let moving: Vec<bool> = (first..last)
            .flat_map(|line| (from..to).map(move |along| (along, line)))
            .map(|(along, line)| {
                let (x, y) = self.axis(along, line);
                self.moving(between, x, y)
            })
            .collect();
        let moving = grown(&moving, breadth, MARGIN);
        let cost = |line: i64, step: usize| {
            let (x, y) = self.axis(from + step as i64, line);
            let seen = match (self.sample(&old, x, y), self.sample(&new, x, y)) {
                (Some(a), Some(b)) if !a.fixed && !b.fixed => distance(a.color, b.color),
                _ => 765,
            };
            let crossed = moving[(line - first) as usize * breadth + step];
            seen + if crossed { MOTION_COST } else { 0 }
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

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    (0..3).map(|c| u32::from(a[c].abs_diff(b[c]))).sum()
}

fn span(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(low, high), value| {
        (low.min(value), high.max(value))
    })
}
