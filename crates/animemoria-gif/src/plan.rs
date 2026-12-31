const QUALITY: u8 = 90;
const LOWER_QUALITY: u8 = 70;
const LOWEST_QUALITY: u8 = 30;
const NARROWEST: u32 = 240;
const FPS: u32 = 30;
const LOWEST_FPS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    pub width: u32,
    pub fps: u32,
    pub quality: u8,
}

impl Attempt {
    pub fn first(width: u32) -> Self {
        Self {
            width,
            fps: FPS,
            quality: QUALITY,
        }
    }

    pub fn smaller(self, bytes: u64, limit: u64) -> Option<Self> {
        let ratio = limit as f64 / bytes.max(1) as f64;
        if self.quality > LOWER_QUALITY {
            return Some(Self {
                quality: LOWER_QUALITY,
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
        (self.quality > LOWEST_QUALITY).then_some(Self {
            quality: LOWEST_QUALITY,
            ..self
        })
    }
}
