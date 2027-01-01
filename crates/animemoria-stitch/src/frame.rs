use std::sync::Arc;

use thiserror::Error;

#[derive(Debug, Error, Clone, Copy, PartialEq)]
pub enum StitchError {
    #[error("RGB buffer does not match a frame of at least 32x32")]
    InvalidFrame,
    #[error("frames differ in size")]
    SizeMismatch,
    #[error("fewer than two distinct frames")]
    NoMotion,
    #[error("there is nothing to compose")]
    NothingPlaced,
    #[error("picture cannot be written")]
    Output,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    width: usize,
    height: usize,
    rgb: Arc<[u8]>,
}

impl Frame {
    pub fn new(width: usize, height: usize, rgb: Vec<u8>) -> Result<Self, StitchError> {
        const SMALLEST: usize = 32;
        if width < SMALLEST || height < SMALLEST || rgb.len() != width * height * 3 {
            return Err(StitchError::InvalidFrame);
        }
        Ok(Self {
            width,
            height,
            rgb: rgb.into(),
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    pub(crate) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let at = (y * self.width + x) * 3;
        [self.rgb[at], self.rgb[at + 1], self.rgb[at + 2]]
    }

    pub(crate) fn gray(&self, scale: usize) -> Gray {
        let (width, height) = (self.width / scale, self.height / scale);
        let mut values = Vec::with_capacity(width * height);
        let area = (scale * scale) as f32;
        for y in 0..height {
            for x in 0..width {
                let mut total = 0.0;
                for dy in 0..scale {
                    for dx in 0..scale {
                        total += self.luminance(x * scale + dx, y * scale + dy);
                    }
                }
                values.push(total / area);
            }
        }
        Gray {
            width,
            height,
            values,
        }
    }

    fn luminance(&self, x: usize, y: usize) -> f32 {
        let [r, g, b] = self.pixel(x, y).map(f32::from);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub(crate) fn gray_area(
        &self,
        (left, top): (isize, isize),
        (width, height): (usize, usize),
    ) -> Gray {
        let within = |at: isize, length: usize| at.clamp(0, length as isize - 1) as usize;
        let values = (top..top + height as isize)
            .flat_map(|y| (left..left + width as isize).map(move |x| (x, y)))
            .map(|(x, y)| self.luminance(within(x, self.width), within(y, self.height)))
            .collect();
        Gray {
            width,
            height,
            values,
        }
    }

    pub fn differs_from(&self, other: &Self) -> bool {
        const DUPLICATE_DIFFERENCE_MAX: f32 = 1.0;
        let total: u64 = self
            .rgb
            .iter()
            .zip(other.rgb.iter())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        total as f32 / self.rgb.len() as f32 > DUPLICATE_DIFFERENCE_MAX
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Gray {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Gray {
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.values[y * self.width + x]
    }

    pub fn softened(&self) -> Self {
        let blurred = |values: &[f32], step: usize, length: usize| -> Vec<f32> {
            (0..values.len())
                .map(|at| {
                    let position = at / step % length;
                    let before = if position > 0 { at - step } else { at };
                    let after = if position + 1 < length { at + step } else { at };
                    (values[before] + 2.0 * values[at] + values[after]) / 4.0
                })
                .collect()
        };
        let across = blurred(&self.values, 1, self.width);
        Self {
            values: blurred(&across, self.width, self.height),
            ..*self
        }
    }
}

pub(crate) fn same_size(frames: &[Frame]) -> Result<(), StitchError> {
    let mut sizes = frames.iter().map(|f| (f.width, f.height));
    let first = sizes.next();
    if sizes.all(|size| Some(size) == first) {
        Ok(())
    } else {
        Err(StitchError::SizeMismatch)
    }
}
