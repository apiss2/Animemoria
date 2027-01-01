use crate::Frame;
use crate::frame::Gray;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Match {
    pub at: (f64, f64),
    pub offset: (f64, f64),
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
    const COLUMNS: usize = 16;
    const ROWS: usize = 10;
    const CORNER_MIN: f32 = 20.0;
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

fn difference(
    a: &Gray,
    b: &Gray,
    at: (usize, usize),
    to: (usize, usize),
    reach: usize,
    cost: impl Fn(f32) -> f32,
) -> f32 {
    let size = reach * 2 + 1;
    let mut total = 0.0;
    for v in 0..size {
        let row_a = (at.1 + v - reach) * a.width + at.0 - reach;
        let row_b = (to.1 + v - reach) * b.width + to.0 - reach;
        total += a.values[row_a..row_a + size]
            .iter()
            .zip(&b.values[row_b..row_b + size])
            .map(|(x, y)| cost(x - y))
            .sum::<f32>();
    }
    total / (size * size) as f32
}

fn vertex(before: f32, middle: f32, after: f32) -> f64 {
    let curve = before - 2.0 * middle + after;
    if curve <= f32::EPSILON {
        return 0.0;
    }
    f64::from((before - after) / (2.0 * curve)).clamp(-0.5, 0.5)
}

pub(crate) struct Search {
    pub reach: usize,
    pub window: isize,
}

impl Search {
    const MATCH_ERROR_MAX: f32 = 40.0;

    pub fn find_between(
        &self,
        to: &Frame,
        from: &Frame,
        (x, y): (usize, usize),
        around: (isize, isize),
    ) -> Option<Match> {
        let reach = self.reach as isize;
        let margin = reach + self.window + 1;
        let span = |center: isize, limit: usize| {
            let first = (center - margin).clamp(0, limit as isize);
            let end = (center + margin + 1).clamp(first, limit as isize);
            (first, (end - first) as usize)
        };
        let (left, width) = span(x as isize + around.0, from.width());
        let (top, height) = span(y as isize + around.1, from.height());
        let side = self.reach * 2 + 1;
        let patch = to.gray_area((x as isize - reach, y as isize - reach), (side, side));
        let area = from.gray_area((left, top), (width, height));
        let shift = (left + reach - x as isize, top + reach - y as isize);
        let local = (around.0 - shift.0, around.1 - shift.1);
        let found = self.find(&patch, &area, (self.reach, self.reach), local)?;
        Some(Match {
            at: (x as f64, y as f64),
            offset: (
                found.offset.0 + shift.0 as f64,
                found.offset.1 + shift.1 as f64,
            ),
        })
    }

    pub fn find(
        &self,
        to: &Gray,
        from: &Gray,
        at: (usize, usize),
        around: (isize, isize),
    ) -> Option<Match> {
        let score = |dx, dy| self.score(to, from, at, (dx, dy), f32::abs);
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
        let (_, dx, dy) = best.filter(|b| b.0 <= Self::MATCH_ERROR_MAX)?;
        let squared = |x, y| self.score(to, from, at, (x, y), |d| d * d);
        let middle = squared(dx, dy)?;
        let near = |x, y| squared(x, y).unwrap_or(middle);
        Some(Match {
            at: (at.0 as f64, at.1 as f64),
            offset: (
                dx as f64 + vertex(near(dx - 1, dy), middle, near(dx + 1, dy)),
                dy as f64 + vertex(near(dx, dy - 1), middle, near(dx, dy + 1)),
            ),
        })
    }

    fn score(
        &self,
        to: &Gray,
        from: &Gray,
        at: (usize, usize),
        (dx, dy): (isize, isize),
        cost: impl Fn(f32) -> f32,
    ) -> Option<f32> {
        let reach = self.reach as isize;
        let x = at.0 as isize + dx;
        let y = at.1 as isize + dy;
        let inside = x >= reach
            && y >= reach
            && x + reach < from.width as isize
            && y + reach < from.height as isize;
        inside.then(|| difference(to, from, at, (x as usize, y as usize), self.reach, cost))
    }
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    const INLIER_DISTANCE: f64 = 1.0;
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
