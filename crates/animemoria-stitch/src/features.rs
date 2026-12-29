use crate::frame::Gray;

const COLUMNS: usize = 16;
const ROWS: usize = 10;
const CORNER_MIN: f32 = 20.0;
const INLIER_DISTANCE: f64 = 1.0;
const MATCH_ERROR_MAX: f32 = 40.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Match {
    pub at: (f64, f64),
    pub offset: (f64, f64),
    pub error: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Consensus {
    pub offset: (f64, f64),
    pub share: f64,
    pub count: usize,
}

fn cornerness(gray: &Gray, x: usize, y: usize) -> f32 {
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for v in y - 2..=y + 2 {
        for u in x - 2..=x + 2 {
            let dx = gray.at(u + 1, v) - gray.at(u - 1, v);
            let dy = gray.at(u, v + 1) - gray.at(u, v - 1);
            xx += dx * dx;
            yy += dy * dy;
            xy += dx * dy;
        }
    }
    let spread = ((xx - yy) * (xx - yy) + 4.0 * xy * xy).sqrt();
    (xx + yy - spread) / 50.0
}

pub(crate) fn corners(gray: &Gray, fixed: &[bool], reach: usize) -> Vec<(usize, usize)> {
    let margin = reach + 3;
    if gray.width <= margin * 2 || gray.height <= margin * 2 {
        return Vec::new();
    }
    let (cell_width, cell_height) = (
        (gray.width - margin * 2).div_ceil(COLUMNS),
        (gray.height - margin * 2).div_ceil(ROWS),
    );
    let mut found = Vec::new();
    for top in (margin..gray.height - margin).step_by(cell_height) {
        for left in (margin..gray.width - margin).step_by(cell_width) {
            let mut best = (CORNER_MIN, None);
            for y in (top..(top + cell_height).min(gray.height - margin)).step_by(2) {
                for x in (left..(left + cell_width).min(gray.width - margin)).step_by(2) {
                    if fixed[y * gray.width + x] {
                        continue;
                    }
                    let strength = cornerness(gray, x, y);
                    if strength > best.0 {
                        best = (strength, Some((x, y)));
                    }
                }
            }
            found.extend(best.1);
        }
    }
    found
}

fn difference(a: &Gray, b: &Gray, at: (usize, usize), to: (usize, usize), reach: usize) -> f32 {
    let size = reach * 2 + 1;
    let mut total = 0.0;
    for v in 0..size {
        let row_a = (at.1 + v - reach) * a.width + at.0 - reach;
        let row_b = (to.1 + v - reach) * b.width + to.0 - reach;
        total += a.values[row_a..row_a + size]
            .iter()
            .zip(&b.values[row_b..row_b + size])
            .map(|(x, y)| (x - y).abs())
            .sum::<f32>();
    }
    total / (size * size) as f32
}

fn vertex(before: f32, middle: f32, after: f32) -> f64 {
    let slope = (before - middle).max(after - middle);
    if slope <= f32::EPSILON {
        return 0.0;
    }
    f64::from((before - after) / (2.0 * slope)).clamp(-0.5, 0.5)
}

pub(crate) struct Search {
    pub reach: usize,
    pub window: isize,
}

impl Search {
    pub fn find(
        &self,
        to: &Gray,
        from: &Gray,
        at: (usize, usize),
        around: (isize, isize),
    ) -> Option<Match> {
        let reach = self.reach as isize;
        let score = |dx: isize, dy: isize| {
            let x = at.0 as isize + dx;
            let y = at.1 as isize + dy;
            let inside = x >= reach
                && y >= reach
                && x + reach < from.width as isize
                && y + reach < from.height as isize;
            inside.then(|| difference(to, from, at, (x as usize, y as usize), self.reach))
        };
        let mut best: Option<(f32, isize, isize)> = None;
        for dy in around.1 - self.window..=around.1 + self.window {
            for dx in around.0 - self.window..=around.0 + self.window {
                if let Some(error) = score(dx, dy)
                    && best.is_none_or(|b| error < b.0)
                {
                    best = Some((error, dx, dy));
                }
            }
        }
        let (error, dx, dy) = best.filter(|b| b.0 <= MATCH_ERROR_MAX)?;
        let near = |x, y| score(x, y).unwrap_or(error);
        Some(Match {
            at: (at.0 as f64, at.1 as f64),
            error,
            offset: (
                dx as f64 + vertex(near(dx - 1, dy), error, near(dx + 1, dy)),
                dy as f64 + vertex(near(dx, dy - 1), error, near(dx, dy + 1)),
            ),
        })
    }
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= INLIER_DISTANCE && (a.1 - b.1).abs() <= INLIER_DISTANCE
}

pub(crate) fn consensus(matches: &[Match]) -> Option<Consensus> {
    let support = |center: (f64, f64)| matches.iter().filter(move |m| close(m.offset, center));
    let center = matches
        .iter()
        .max_by_key(|m| support(m.offset).count())?
        .offset;
    let count = support(center).count();
    let sum = support(center).fold((0.0, 0.0), |s, m| (s.0 + m.offset.0, s.1 + m.offset.1));
    Some(Consensus {
        offset: (sum.0 / count as f64, sum.1 / count as f64),
        share: count as f64 / matches.len() as f64,
        count,
    })
}

pub(crate) fn outliers(matches: &[Match], offset: (f64, f64)) -> Vec<Match> {
    matches
        .iter()
        .filter(|m| !close(m.offset, offset))
        .copied()
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Similarity {
    pub scale: f64,
    pub angle: f64,
    pub share: f64,
}

struct Model {
    scale: (f64, f64),
    shift: (f64, f64),
}

impl Model {
    fn through(a: Match, b: Match) -> Option<Self> {
        let target = |m: Match| (m.at.0 + m.offset.0, m.at.1 + m.offset.1);
        let source = (b.at.0 - a.at.0, b.at.1 - a.at.1);
        let image = (target(b).0 - target(a).0, target(b).1 - target(a).1);
        let length = source.0 * source.0 + source.1 * source.1;
        if length < 400.0 {
            return None;
        }
        let scale = (
            (image.0 * source.0 + image.1 * source.1) / length,
            (image.1 * source.0 - image.0 * source.1) / length,
        );
        let turned = (
            scale.0 * a.at.0 - scale.1 * a.at.1,
            scale.1 * a.at.0 + scale.0 * a.at.1,
        );
        Some(Self {
            scale,
            shift: (target(a).0 - turned.0, target(a).1 - turned.1),
        })
    }

    fn explains(&self, m: &Match) -> bool {
        let predicted = (
            self.scale.0 * m.at.0 - self.scale.1 * m.at.1 + self.shift.0,
            self.scale.1 * m.at.0 + self.scale.0 * m.at.1 + self.shift.1,
        );
        close(predicted, (m.at.0 + m.offset.0, m.at.1 + m.offset.1))
    }
}

pub(crate) fn similarity(matches: &[Match]) -> Option<Similarity> {
    let half = matches.len() / 2;
    let (model, count) = (0..half)
        .filter_map(|i| Model::through(matches[i], matches[i + half]))
        .map(|model| {
            let count = matches.iter().filter(|m| model.explains(m)).count();
            (model, count)
        })
        .max_by_key(|(_, count)| *count)?;
    Some(Similarity {
        scale: model.scale.0.hypot(model.scale.1),
        angle: model.scale.1.atan2(model.scale.0),
        share: count as f64 / matches.len() as f64,
    })
}
