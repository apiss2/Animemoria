use crate::frame::Gray;
use crate::sample::catmull_rom;

const ITERATIONS: usize = 5;
const DRIFT_MAX: f64 = 1.0;
const SETTLED: f64 = 0.005;
const PATCHES_MAX: usize = 64;

fn between(image: &Gray, x: f64, y: f64) -> Option<f32> {
    let (left, top) = (x.floor(), y.floor());
    let inside = left >= 1.0
        && top >= 1.0
        && left + 2.0 < image.width as f64
        && top + 2.0 < image.height as f64;
    inside.then(|| {
        let across = catmull_rom((x - left) as f32);
        let down = catmull_rom((y - top) as f32);
        let (left, top) = (left as usize - 1, top as usize - 1);
        let mut total = 0.0;
        for (row, down) in down.into_iter().enumerate() {
            for (column, across) in across.into_iter().enumerate() {
                total += down * across * image.at(left + column, top + row);
            }
        }
        total
    })
}

pub(crate) struct Pair<'a> {
    pub to: &'a Gray,
    pub from: &'a Gray,
    pub fixed: &'a [bool],
}

impl Pair<'_> {
    fn still(&self, x: f64, y: f64) -> bool {
        let (x, y) = (x.round(), y.round());
        let inside = x >= 0.0 && y >= 0.0 && (x as usize) < self.to.width;
        inside && self.fixed.get(y as usize * self.to.width + x as usize) == Some(&true)
    }
}

#[derive(Default)]
struct Normal {
    xx: f64,
    xy: f64,
    yy: f64,
    x: f64,
    y: f64,
}

impl Normal {
    fn add(&mut self, pair: &Pair, (x, y): (usize, usize), offset: (f64, f64)) {
        let Pair { to, from, .. } = *pair;
        let source = (x as f64 + offset.0, y as f64 + offset.1);
        if pair.still(x as f64, y as f64) || pair.still(source.0, source.1) {
            return;
        }
        let Some(seen) = between(from, source.0, source.1) else {
            return;
        };
        let across = f64::from(to.at(x + 1, y) - to.at(x - 1, y)) / 2.0;
        let down = f64::from(to.at(x, y + 1) - to.at(x, y - 1)) / 2.0;
        let residual = f64::from(seen - to.at(x, y));
        self.xx += across * across;
        self.xy += across * down;
        self.yy += down * down;
        self.x += across * residual;
        self.y += down * residual;
    }

    fn step(&self) -> Option<(f64, f64)> {
        let determinant = self.xx * self.yy - self.xy * self.xy;
        (determinant > f64::EPSILON).then_some((
            (self.yy * self.x - self.xy * self.y) / determinant,
            (self.xx * self.y - self.xy * self.x) / determinant,
        ))
    }
}

pub(crate) fn refine(
    pair: &Pair,
    centers: &[(usize, usize)],
    reach: usize,
    start: (f64, f64),
) -> (f64, f64) {
    let inside = |&(x, y): &(usize, usize)| {
        let (width, height) = (pair.to.width, pair.to.height);
        x > reach && y > reach && x + reach + 1 < width && y + reach + 1 < height
    };
    let usable: Vec<(usize, usize)> = centers.iter().copied().filter(inside).collect();
    let every = usable.len().div_ceil(PATCHES_MAX).max(1);
    let mut offset = start;
    for _ in 0..ITERATIONS {
        let mut normal = Normal::default();
        for &(x, y) in usable.iter().step_by(every) {
            for v in y - reach..=y + reach {
                for u in x - reach..=x + reach {
                    normal.add(pair, (u, v), offset);
                }
            }
        }
        let Some(step) = normal.step() else {
            break;
        };
        offset = (offset.0 - step.0, offset.1 - step.1);
        if step.0.abs() < SETTLED && step.1.abs() < SETTLED {
            break;
        }
    }
    let near = (offset.0 - start.0).abs() <= DRIFT_MAX && (offset.1 - start.1).abs() <= DRIFT_MAX;
    if near { offset } else { start }
}
