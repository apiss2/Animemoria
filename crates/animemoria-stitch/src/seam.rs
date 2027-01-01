use crate::sample::Sample;

#[derive(Debug)]
pub(crate) struct Cut {
    pub layer: usize,
    pub first: i64,
    pub at: Vec<i64>,
}

impl Cut {
    pub fn weight(&self, along: i64, cross: i64) -> f32 {
        const FEATHER: f32 = 6.0;
        let line = (cross - self.first).clamp(0, self.at.len() as i64 - 1);
        let past = (along - self.at[line as usize]) as f32 + 0.5;
        (past / (2.0 * FEATHER) + 0.5).clamp(0.0, 1.0)
    }
}

pub(crate) fn keys(ordered: &[(usize, i64)], length: usize) -> Vec<usize> {
    const STRIDE: f64 = 0.25;
    let stride = ((length as f64 * STRIDE) as i64).max(1);
    let mut kept: Vec<(usize, i64)> = Vec::new();
    for &(layer, along) in ordered {
        if kept.last().is_none_or(|last| along - last.1 >= stride) {
            kept.push((layer, along));
        }
    }
    if let Some(&end) = ordered.last()
        && kept.last().is_some_and(|last| last.0 != end.0)
    {
        kept.push(end);
    }
    kept.into_iter().map(|key| key.0).collect()
}

#[derive(Default)]
pub(crate) struct Blend {
    total: [f32; 3],
    covered: f32,
}

impl Blend {
    pub fn under(&mut self, sample: Sample, weight: f32) {
        let share = (1.0 - self.covered) * weight;
        for (total, value) in self.total.iter_mut().zip(sample.color) {
            *total += share * f32::from(value);
        }
        self.covered += share;
    }

    pub fn full(&self) -> bool {
        self.covered >= 1.0
    }

    pub fn color(&self) -> Option<[u8; 3]> {
        (self.covered > 0.0).then(|| {
            self.total
                .map(|total| (total / self.covered).round().clamp(0.0, 255.0) as u8)
        })
    }
}
