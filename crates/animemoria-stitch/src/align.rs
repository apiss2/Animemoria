use rayon::prelude::*;
use rustfft::num_complex::Complex32;

use crate::correlate::Transform;
use crate::features::{self, Consensus, Match, Search};
use crate::frame::{Gray, same_size};
use crate::mask::{self, Area};
use crate::{Frame, StitchError, is_cut};

const WORKING_WIDTH: usize = 640;
const SPANS: [usize; 4] = [1, 2, 4, 8];
const PATCH: usize = 5;
const WINDOW: isize = 8;
const FEATURES_MIN: usize = 8;
const SHARE_MIN: f64 = 0.4;
const CORRELATION_MIN: f64 = 0.6;
const ZOOM_MIN: f64 = 0.004;
const TURN_MIN: f64 = 0.004;
const LAYER_SHARE_MIN: f64 = 0.2;
const LAYER_ERROR_MAX: f32 = 12.0;
const FADE_MIN: f64 = 6.0;
const DOUBTFUL_WEIGHT: f64 = 0.01;
const REFINEMENTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Unreliable,
    Cut,
    Zoom,
    Rotation,
    Layers,
    Fade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Issue {
    pub from: usize,
    pub to: usize,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub frame: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    pub placements: Vec<Placement>,
    pub issues: Vec<Issue>,
    pub fixed: Vec<bool>,
}

impl Alignment {
    pub fn confident(&self) -> bool {
        self.issues.is_empty()
    }
}

struct Prepared {
    index: usize,
    gray: Gray,
    spectrum: Vec<Complex32>,
}

struct Link {
    from: usize,
    to: usize,
    offset: (f64, f64),
    weight: f64,
    reason: Option<Reason>,
}

#[derive(Clone, Copy)]
struct Overlap {
    correlation: f64,
    brightening: f64,
}

struct Aligner<'a> {
    frames: &'a [Frame],
    scale: usize,
    fixed: Vec<bool>,
    transform: Transform,
    prepared: Vec<Prepared>,
}

pub fn align(frames: &[Frame], manual: &[Area]) -> Result<Alignment, StitchError> {
    same_size(frames)?;
    let distinct = distinct(frames);
    if distinct.len() < 2 {
        return Err(StitchError::NoMotion);
    }
    let aligner = Aligner::new(frames, &distinct, manual);
    let links = aligner.links();
    let xs = solve(distinct.len(), &links, |link| link.offset.0);
    let ys = solve(distinct.len(), &links, |link| link.offset.1);
    let still = |values: &[f64]| values.iter().all(|v| v.abs() < 1.0);
    let issues: Vec<Issue> = links
        .iter()
        .filter(|link| link.to == link.from + 1)
        .filter_map(|link| {
            link.reason.map(|reason| Issue {
                from: distinct[link.from],
                to: distinct[link.to],
                reason,
            })
        })
        .collect();
    if issues.is_empty() && still(&xs) && still(&ys) {
        return Err(StitchError::NoMotion);
    }
    let placements = distinct
        .iter()
        .zip(xs.into_iter().zip(ys))
        .map(|(frame, (x, y))| Placement {
            frame: *frame,
            x,
            y,
        })
        .collect();
    Ok(Alignment {
        placements,
        issues,
        fixed: aligner.fixed,
    })
}

fn distinct(frames: &[Frame]) -> Vec<usize> {
    let mut kept: Vec<usize> = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        if kept
            .last()
            .is_none_or(|last| frames[*last].differs_from(frame))
        {
            kept.push(index);
        }
    }
    kept
}

impl<'a> Aligner<'a> {
    fn new(frames: &'a [Frame], distinct: &[usize], manual: &[Area]) -> Self {
        let used: Vec<&Frame> = distinct.iter().map(|i| &frames[*i]).collect();
        let fixed = mask::fixed(&used, manual);
        let width = used[0].width();
        let scale = width.div_ceil(WORKING_WIDTH).max(1);
        let (small_width, small_height) = (width / scale, used[0].height() / scale);
        let small_fixed: Vec<bool> = (0..small_width * small_height)
            .map(|at| {
                let (x, y) = (at % small_width, at / small_width);
                fixed[(y * scale + scale / 2) * width + x * scale + scale / 2]
            })
            .collect();
        let transform = Transform::new(small_width, small_height);
        let prepared = distinct
            .par_iter()
            .map(|index| {
                let gray = frames[*index].gray(scale);
                let spectrum = transform.spectrum(&gray, &small_fixed);
                Prepared {
                    index: *index,
                    gray,
                    spectrum,
                }
            })
            .collect();
        Self {
            frames,
            scale,
            fixed,
            transform,
            prepared,
        }
    }

    fn small_fixed(&self, x: usize, y: usize) -> bool {
        let width = self.frames[0].width();
        let half = self.scale / 2;
        self.fixed[(y * self.scale + half) * width + x * self.scale + half]
    }

    fn links(&self) -> Vec<Link> {
        let count = self.prepared.len();
        let mut links: Vec<Link> = (0..count - 1)
            .into_par_iter()
            .map(|from| self.link(from, from + 1, None))
            .collect();
        let steps: Vec<(f64, f64)> = links.iter().map(|link| link.offset).collect();
        let longer: Vec<Link> = SPANS[1..]
            .iter()
            .flat_map(|span| (0..count.saturating_sub(*span)).map(move |from| (from, from + span)))
            .collect::<Vec<_>>()
            .into_par_iter()
            .map(|(from, to)| {
                let expected = steps[from..to]
                    .iter()
                    .fold((0.0, 0.0), |s, o| (s.0 + o.0, s.1 + o.1));
                self.link(from, to, Some(expected))
            })
            .filter(|link| link.reason.is_none())
            .collect();
        links.extend(longer);
        links
    }

    fn link(&self, from: usize, to: usize, expected: Option<(f64, f64)>) -> Link {
        let (a, b) = (&self.prepared[from], &self.prepared[to]);
        let peaks = self.transform.peaks(&a.spectrum, &b.spectrum);
        let guess = self.coarse(a, b, &peaks, expected);
        let overlap = self.overlap(&a.gray, &b.gray, guess);
        let correlation = overlap.correlation;
        let matches = self.matches(&a.gray, &b.gray, guess);
        let agreed = features::consensus(&matches)
            .filter(|c| c.count >= FEATURES_MIN && c.share >= SHARE_MIN);
        let offset = match agreed {
            Some(consensus) => self.refined(a.index, b.index, &matches, consensus),
            None => (
                guess.0 as f64 * self.scale as f64,
                guess.1 as f64 * self.scale as f64,
            ),
        };
        let share = agreed.map_or(0.0, |c| c.share);
        let reason = self.doubt(a, b, &matches, agreed, overlap).or_else(|| {
            let moving = agreed.filter(|_| expected.is_none())?;
            self.layered(a, b, &matches, moving, &peaks)
                .then_some(Reason::Layers)
        });
        let weight = share.max(correlation).max(DOUBTFUL_WEIGHT);
        Link {
            from,
            to,
            offset,
            weight: if reason.is_some() {
                DOUBTFUL_WEIGHT
            } else {
                weight
            },
            reason,
        }
    }

    fn coarse(
        &self,
        a: &Prepared,
        b: &Prepared,
        peaks: &[(isize, isize)],
        expected: Option<(f64, f64)>,
    ) -> (isize, isize) {
        let (width, height) = (a.gray.width as isize, a.gray.height as isize);
        let wrapped = peaks.iter().flat_map(|(x, y)| {
            [-width, 0, width]
                .into_iter()
                .flat_map(move |u| [-height, 0, height].map(|v| (x + u, y + v)))
        });
        let possible =
            |(x, y): &(isize, isize)| x.abs() < width * 3 / 4 && y.abs() < height * 3 / 4;
        match expected {
            Some((x, y)) => {
                let target = (x / self.scale as f64, y / self.scale as f64);
                let distance = |(u, v): &(isize, isize)| {
                    (*u as f64 - target.0).abs() + (*v as f64 - target.1).abs()
                };
                wrapped
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                    .unwrap_or_default()
            }
            None => {
                wrapped
                    .chain([(0, 0)])
                    .filter(possible)
                    .map(|offset| (offset, self.overlap(&a.gray, &b.gray, offset).correlation))
                    .fold(((0, 0), f64::MIN), |best, next| {
                        if next.1 > best.1 { next } else { best }
                    })
                    .0
            }
        }
    }

    fn overlap(&self, from: &Gray, to: &Gray, offset: (isize, isize)) -> Overlap {
        let (width, height) = (from.width as isize, from.height as isize);
        let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for y in (0.max(-offset.1)..height.min(height - offset.1)).step_by(2) {
            for x in (0.max(-offset.0)..width.min(width - offset.0)).step_by(2) {
                let source = ((x + offset.0) as usize, (y + offset.1) as usize);
                if self.small_fixed(x as usize, y as usize) || self.small_fixed(source.0, source.1)
                {
                    continue;
                }
                let a = f64::from(from.at(source.0, source.1));
                let b = f64::from(to.at(x as usize, y as usize));
                n += 1.0;
                sa += a;
                sb += b;
                saa += a * a;
                sbb += b * b;
                sab += a * b;
            }
        }
        let enough = n >= f64::from((width * height) as u32) / 32.0;
        let scale = ((saa - sa * sa / n) * (sbb - sb * sb / n)).sqrt();
        if enough && scale > 0.0 {
            Overlap {
                correlation: (sab - sa * sb / n) / scale,
                brightening: (sb - sa) / n,
            }
        } else {
            Overlap {
                correlation: -1.0,
                brightening: 0.0,
            }
        }
    }

    fn matches(&self, from: &Gray, to: &Gray, guess: (isize, isize)) -> Vec<Match> {
        let fixed: Vec<bool> = (0..to.width * to.height)
            .map(|at| self.small_fixed(at % to.width, at / to.width))
            .collect();
        let search = Search {
            reach: PATCH,
            window: WINDOW,
        };
        features::corners(to, &fixed, PATCH)
            .into_iter()
            .filter_map(|at| search.find(to, from, at, guess))
            .collect()
    }

    fn refined(
        &self,
        from: usize,
        to: usize,
        matches: &[Match],
        consensus: Consensus,
    ) -> (f64, f64) {
        let scale = self.scale as f64;
        let coarse = (consensus.offset.0 * scale, consensus.offset.1 * scale);
        if self.scale == 1 {
            return coarse;
        }
        let (a, b) = (self.frames[from].gray(1), self.frames[to].gray(1));
        let search = Search {
            reach: PATCH * 2,
            window: self.scale as isize,
        };
        let around = (coarse.0.round() as isize, coarse.1.round() as isize);
        let fine: Vec<Match> = matches
            .iter()
            .filter(|m| {
                (m.offset.0 - consensus.offset.0).abs() <= 1.0
                    && (m.offset.1 - consensus.offset.1).abs() <= 1.0
            })
            .filter_map(|m| {
                let at = (m.at.0 as usize * self.scale, m.at.1 as usize * self.scale);
                let reach = search.reach;
                let inside = at.0 >= reach
                    && at.1 >= reach
                    && at.0 + reach < b.width
                    && at.1 + reach < b.height;
                inside.then(|| search.find(&b, &a, at, around)).flatten()
            })
            .collect();
        features::consensus(&fine).map_or(coarse, |c| c.offset)
    }

    fn layered(
        &self,
        a: &Prepared,
        b: &Prepared,
        matches: &[Match],
        moving: Consensus,
        peaks: &[(isize, isize)],
    ) -> bool {
        let near = |offset: (f64, f64)| {
            (offset.0 - moving.offset.0).abs() <= 2.0 && (offset.1 - moving.offset.1).abs() <= 2.0
        };
        let enough = |found: &[Match]| {
            let exact: Vec<Match> = found
                .iter()
                .filter(|m| m.error <= LAYER_ERROR_MAX)
                .copied()
                .collect();
            features::consensus(&exact).is_some_and(|second| {
                !near(second.offset)
                    && second.count >= FEATURES_MIN
                    && second.count as f64 / matches.len() as f64 >= LAYER_SHARE_MIN
            })
        };
        enough(&features::outliers(matches, moving.offset))
            || peaks
                .iter()
                .filter(|peak| !near((peak.0 as f64, peak.1 as f64)))
                .any(|peak| enough(&self.matches(&a.gray, &b.gray, *peak)))
    }

    fn doubt(
        &self,
        a: &Prepared,
        b: &Prepared,
        matches: &[Match],
        agreed: Option<Consensus>,
        overlap: Overlap,
    ) -> Option<Reason> {
        let correlation = overlap.correlation;
        let enough = matches.len() >= FEATURES_MIN * 2;
        if let Some(found) = enough.then(|| features::similarity(matches)).flatten() {
            let explains =
                found.share >= SHARE_MIN && found.share > agreed.map_or(0.0, |c| c.share) + 0.15;
            if explains && (found.scale - 1.0).abs() > ZOOM_MIN {
                return Some(Reason::Zoom);
            }
            if explains && found.angle.abs() > TURN_MIN {
                return Some(Reason::Rotation);
            }
        }
        if overlap.brightening.abs() > FADE_MIN && correlation >= CORRELATION_MIN {
            return Some(Reason::Fade);
        }
        if agreed.is_some() || correlation >= CORRELATION_MIN {
            return None;
        }
        if is_cut(&self.frames[a.index], &self.frames[b.index]) {
            Some(Reason::Cut)
        } else {
            Some(Reason::Unreliable)
        }
    }
}

fn solve(count: usize, links: &[Link], component: impl Fn(&Link) -> f64) -> Vec<f64> {
    let mut weights: Vec<f64> = links.iter().map(|link| link.weight).collect();
    let mut solution = vec![0.0; count];
    for _ in 0..REFINEMENTS {
        solution = least_squares(count, links, &weights, &component);
        for (weight, link) in weights.iter_mut().zip(links) {
            let residual = (solution[link.to] - solution[link.from] - component(link)).abs();
            *weight = link.weight / (residual * 2.0).max(1.0).powi(2);
        }
    }
    solution
}

fn least_squares(
    count: usize,
    links: &[Link],
    weights: &[f64],
    component: impl Fn(&Link) -> f64,
) -> Vec<f64> {
    let size = count - 1;
    let mut rows = vec![vec![0.0; size + 1]; size];
    for (link, weight) in links.iter().zip(weights) {
        let ends = [(link.from, -1.0), (link.to, 1.0)];
        for (node, sign) in ends.into_iter().filter(|end| end.0 != 0) {
            let row = &mut rows[node - 1];
            for (other, other_sign) in ends.into_iter().filter(|end| end.0 != 0) {
                row[other - 1] += weight * sign * other_sign;
            }
            row[size] += weight * sign * component(link);
        }
    }
    for pivot in 0..size {
        let (done, rest) = rows.split_at_mut(pivot + 1);
        let source = &done[pivot];
        for row in rest {
            let factor = row[pivot] / source[pivot];
            if factor != 0.0 {
                for (value, base) in row.iter_mut().zip(source).skip(pivot) {
                    *value -= factor * base;
                }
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
