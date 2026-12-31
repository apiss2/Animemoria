use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Start,
    End,
    Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeline {
    pub duration: Duration,
    pub range: (Duration, Duration),
}

impl Timeline {
    const REACH: f64 = 10.0;

    pub fn fraction(&self, time: Duration) -> f32 {
        let whole = self.duration.as_secs_f32();
        if whole > 0.0 {
            (time.as_secs_f32() / whole).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn time(&self, x: f64, width: f64) -> Duration {
        let fraction = if width > 0.0 {
            (x / width).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.duration.mul_f64(fraction)
    }

    pub fn hold(&self, x: f64, width: f64) -> Hold {
        let at = |time| f64::from(self.fraction(time)) * width;
        let (start, end) = (at(self.range.0), at(self.range.1));
        let (before, after) = ((x - start).abs(), (x - end).abs());
        if before.min(after) > Self::REACH {
            Hold::Position
        } else if before < after || (before == after && x < start) {
            Hold::Start
        } else {
            Hold::End
        }
    }
}
