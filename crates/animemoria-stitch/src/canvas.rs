use rayon::prelude::*;

use crate::frame::same_size;
use crate::{Frame, Placement, StitchError};

const FOREGROUND_DIFFERENCE: u8 = 30;
const FOREGROUND_GROWTH: usize = 2;
const LARGEST_SIDE: usize = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Background,
    Seam,
    Keep(Vec<usize>),
}

#[derive(Debug, Clone, Copy)]
struct Layer {
    frame: usize,
    left: i64,
    top: i64,
}

#[derive(Debug)]
struct Cut {
    layer: usize,
    first: i64,
    at: Vec<i64>,
}

#[derive(Debug)]
struct Kept {
    layer: usize,
    foreground: Vec<bool>,
}

pub struct Canvas {
    frames: Vec<Frame>,
    fixed: Vec<bool>,
    layers: Vec<Layer>,
    width: usize,
    height: usize,
    sideways: bool,
    cuts: Vec<Cut>,
    kept: Vec<Kept>,
    seam: bool,
}

#[derive(Clone, Copy)]
struct Sample {
    color: [u8; 3],
    fixed: bool,
}

impl Canvas {
    pub fn new(
        frames: &[Frame],
        fixed: &[bool],
        placements: &[Placement],
        mode: &Mode,
    ) -> Result<Self, StitchError> {
        same_size(frames)?;
        let valid = !placements.is_empty()
            && placements
                .iter()
                .all(|p| p.frame < frames.len() && p.x.is_finite() && p.y.is_finite())
            && fixed.len() == frames[0].width() * frames[0].height();
        if !valid {
            return Err(StitchError::NothingPlaced);
        }
        let snapped: Vec<(usize, i64, i64)> = placements
            .iter()
            .map(|p| (p.frame, p.x.round() as i64, p.y.round() as i64))
            .collect();
        let left = snapped.iter().map(|p| p.1).min().unwrap_or(0);
        let top = snapped.iter().map(|p| p.2).min().unwrap_or(0);
        let right = snapped.iter().map(|p| p.1).max().unwrap_or(0);
        let bottom = snapped.iter().map(|p| p.2).max().unwrap_or(0);
        let width = (right - left) as usize + frames[0].width();
        let height = (bottom - top) as usize + frames[0].height();
        if width > LARGEST_SIDE || height > LARGEST_SIDE {
            return Err(StitchError::NothingPlaced);
        }
        let layers = snapped
            .into_iter()
            .map(|(frame, x, y)| Layer {
                frame,
                left: x - left,
                top: y - top,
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
            kept: Vec::new(),
            seam: false,
        };
        match mode {
            Mode::Background => {}
            Mode::Seam => canvas.cut_seams(),
            Mode::Keep(references) => canvas.keep(references),
        }
        Ok(canvas)
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn sample(&self, layer: &Layer, x: i64, y: i64) -> Option<Sample> {
        let frame = &self.frames[layer.frame];
        let (u, v) = (x - layer.left, y - layer.top);
        let inside =
            u >= 0 && v >= 0 && (u as usize) < frame.width() && (v as usize) < frame.height();
        inside.then(|| {
            let (u, v) = (u as usize, v as usize);
            Sample {
                color: frame.pixel(u, v),
                fixed: self.fixed[v * frame.width() + u],
            }
        })
    }

    fn median(&self, x: i64, y: i64, scratch: &mut Vec<Sample>) -> Option<[u8; 3]> {
        scratch.clear();
        scratch.extend(self.layers.iter().filter_map(|l| self.sample(l, x, y)));
        if scratch.iter().any(|s| !s.fixed) {
            scratch.retain(|s| !s.fixed);
        }
        (!scratch.is_empty()).then(|| {
            std::array::from_fn(|channel| {
                let mut values: Vec<u8> = scratch.iter().map(|s| s.color[channel]).collect();
                let middle = values.len() / 2;
                *values.select_nth_unstable(middle).1
            })
        })
    }

    fn keep(&mut self, references: &[usize]) {
        let kept = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| references.contains(&layer.frame))
            .map(|(index, layer)| Kept {
                layer: index,
                foreground: self.foreground(layer),
            })
            .collect();
        self.kept = kept;
    }

    fn foreground(&self, layer: &Layer) -> Vec<bool> {
        let frame = &self.frames[layer.frame];
        let (width, height) = (frame.width(), frame.height());
        let changed: Vec<bool> = (0..width * height)
            .into_par_iter()
            .map_init(Vec::new, |scratch, at| {
                let (u, v) = (at % width, at / width);
                let background = self.median(layer.left + u as i64, layer.top + v as i64, scratch);
                background.is_some_and(|b| {
                    let own = frame.pixel(u, v);
                    (0..3).any(|c| own[c].abs_diff(b[c]) > FOREGROUND_DIFFERENCE)
                })
            })
            .collect();
        let reach = FOREGROUND_GROWTH;
        (0..width * height)
            .into_par_iter()
            .map(|at| {
                let (u, v) = (at % width, at / width);
                (v.saturating_sub(reach)..=(v + reach).min(height - 1)).any(|y| {
                    (u.saturating_sub(reach)..=(u + reach).min(width - 1))
                        .any(|x| changed[y * width + x])
                })
            })
            .collect()
    }

    fn axis(&self, x: i64, y: i64) -> (i64, i64) {
        if self.sideways { (x, y) } else { (y, x) }
    }

    fn cut_seams(&mut self) {
        self.seam = true;
        let mut order: Vec<usize> = (0..self.layers.len()).collect();
        order.sort_by_key(|i| {
            let layer = self.layers[*i];
            (self.axis(layer.left, layer.top).0, *i)
        });
        let cuts = order
            .windows(2)
            .map(|pair| self.cut_between(pair[0], pair[1]))
            .collect();
        self.cuts = cuts;
    }

    fn cut_between(&self, before: usize, after: usize) -> Cut {
        let (old, new) = (self.layers[before], self.layers[after]);
        let frame = &self.frames[0];
        let (long, across) = self.axis(frame.width() as i64, frame.height() as i64);
        let (old_along, old_cross) = self.axis(old.left, old.top);
        let (along, cross) = self.axis(new.left, new.top);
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

    fn owner(&self, x: i64, y: i64) -> Option<Sample> {
        let (along, cross) = self.axis(x, y);
        let past = |cut: &Cut| {
            let line = (cross - cut.first).clamp(0, cut.at.len() as i64 - 1);
            along >= cut.at[line as usize]
        };
        let chosen = self
            .cuts
            .iter()
            .rev()
            .filter(|cut| past(cut))
            .find_map(|cut| self.sample(&self.layers[cut.layer], x, y));
        chosen.filter(|s| !s.fixed)
    }

    fn pixel(&self, x: i64, y: i64, scratch: &mut Vec<Sample>) -> [u8; 4] {
        let kept = self.kept.iter().find_map(|kept| {
            let layer = &self.layers[kept.layer];
            let sample = self.sample(layer, x, y)?;
            let width = self.frames[layer.frame].width();
            let at = (y - layer.top) as usize * width + (x - layer.left) as usize;
            kept.foreground[at].then_some(sample.color)
        });
        let owned = self.seam.then(|| self.owner(x, y)).flatten();
        let color = kept
            .or(owned.map(|s| s.color))
            .or_else(|| self.median(x, y, scratch));
        color.map_or([0; 4], |[r, g, b]| [r, g, b, 255])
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
                    *pixel =
                        self.pixel((x + column * step) as i64, (y + row * step) as i64, scratch);
                }
            });
        rgba
    }
}
