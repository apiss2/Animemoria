const COLORS: u16 = 256;
const FEWER_COLORS: u16 = 128;
const FEWEST_COLORS: u16 = 64;
const NARROWEST: u32 = 240;
const FPS: u32 = 30;
const LOWEST_FPS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    pub width: u32,
    pub fps: u32,
    pub colors: u16,
}

impl Attempt {
    pub fn first(width: u32) -> Self {
        Self {
            width,
            fps: FPS,
            colors: COLORS,
        }
    }

    pub fn smaller(self, bytes: u64, limit: u64) -> Option<Self> {
        let ratio = limit as f64 / bytes.max(1) as f64;
        if self.colors > FEWER_COLORS {
            return Some(Self {
                colors: FEWER_COLORS,
                ..self
            });
        }
        if self.width > NARROWEST {
            let scaled = f64::from(self.width) * (ratio * 0.9).min(0.9).sqrt();
            let width = (scaled as u32 / 2 * 2).max(NARROWEST);
            return Some(Self { width, ..self });
        }
        if self.fps > LOWEST_FPS {
            let scaled = f64::from(self.fps) * ratio.min(0.8);
            let fps = (scaled as u32).max(LOWEST_FPS);
            return Some(Self { fps, ..self });
        }
        (self.colors > FEWEST_COLORS).then_some(Self {
            colors: FEWEST_COLORS,
            ..self
        })
    }
}
