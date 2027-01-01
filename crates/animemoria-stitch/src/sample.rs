use crate::Frame;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Axis {
    start: i64,
    length: i64,
    shift: i64,
    weights: Option<[f32; 4]>,
}

impl Axis {
    pub fn new(offset: f64, length: usize) -> Self {
        const SNAP: f64 = 0.05;
        let offset = if (offset - offset.round()).abs() < SNAP {
            offset.round()
        } else {
            offset
        };
        let shift = offset.ceil();
        let back = shift - offset;
        let weights = (back > 0.0).then(|| catmull_rom(back as f32));
        Self {
            start: offset.round() as i64,
            length: length as i64,
            shift: shift as i64,
            weights,
        }
    }

    pub fn start(self) -> i64 {
        self.start
    }

    fn local(self, at: i64) -> Option<i64> {
        (self.start..self.start + self.length)
            .contains(&at)
            .then(|| at - self.shift)
    }

    fn taps(self, local: i64) -> [(usize, f32); 4] {
        let weights = self.weights.unwrap_or([0.0, 1.0, 0.0, 0.0]);
        let last = self.length - 1;
        std::array::from_fn(|i| ((local + i as i64 - 1).clamp(0, last) as usize, weights[i]))
    }
}

pub(crate) fn catmull_rom(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Sample {
    pub color: [u8; 3],
    pub fixed: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Layer {
    pub frame: usize,
    pub across: Axis,
    pub down: Axis,
}

impl Layer {
    pub fn sample(&self, frame: &Frame, fixed: &[bool], x: i64, y: i64) -> Option<Sample> {
        let (u, v) = (self.across.local(x)?, self.down.local(y)?);
        let (columns, rows) = (self.across.taps(u), self.down.taps(v));
        let exact = self.across.weights.is_none() && self.down.weights.is_none();
        let color = if exact {
            frame.pixel(columns[1].0, rows[1].0)
        } else {
            let mut total = [0.0; 3];
            for (row, down) in rows {
                for (column, across) in columns {
                    let weight = across * down;
                    for (sum, value) in total.iter_mut().zip(frame.pixel(column, row)) {
                        *sum += weight * f32::from(value);
                    }
                }
            }
            total.map(|value| value.round().clamp(0.0, 255.0) as u8)
        };
        Some(Sample {
            color,
            fixed: fixed[rows[1].0 * frame.width() + columns[1].0],
        })
    }
}
