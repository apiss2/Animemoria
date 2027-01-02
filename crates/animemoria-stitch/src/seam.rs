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

pub(crate) fn keys(
    ordered: &[(usize, i64)],
    length: usize,
    differs: impl Fn(usize, usize) -> u64,
) -> Vec<usize> {
    let share = |share: f64| ((length as f64 * share) as i64).max(1);
    let (least, ideal, most) = (share(0.20), share(0.25), share(0.40));
    let Some(&(first, _)) = ordered.first() else {
        return Vec::new();
    };
    let mut kept = vec![first];
    let mut at = 0;
    loop {
        let (layer, along) = ordered[at];
        let ahead = |index: usize| ordered[index].1 - along;
        let Some(start) = (at + 1..ordered.len()).find(|&index| ahead(index) >= least) else {
            break;
        };
        at = (start..ordered.len())
            .take_while(|&index| ahead(index) <= most)
            .min_by_key(|&index| {
                (
                    differs(layer, ordered[index].0),
                    ahead(index).abs_diff(ideal),
                )
            })
            .unwrap_or(start);
        kept.push(ordered[at].0);
    }
    if let Some(&(end, _)) = ordered.last()
        && kept.last() != Some(&end)
    {
        kept.push(end);
    }
    kept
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
