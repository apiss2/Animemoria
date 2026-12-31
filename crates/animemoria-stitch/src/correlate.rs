use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::frame::Gray;

pub(crate) struct Transform {
    width: usize,
    height: usize,
    rows: [Arc<dyn Fft<f32>>; 2],
    columns: [Arc<dyn Fft<f32>>; 2],
}

impl Transform {
    pub fn new(width: usize, height: usize) -> Self {
        let mut planner = FftPlanner::new();
        Self {
            width,
            height,
            rows: [
                planner.plan_fft_forward(width),
                planner.plan_fft_inverse(width),
            ],
            columns: [
                planner.plan_fft_forward(height),
                planner.plan_fft_inverse(height),
            ],
        }
    }

    fn run(&self, mut data: Vec<Complex32>, direction: usize) -> Vec<Complex32> {
        self.rows[direction].process(&mut data);
        let mut column = vec![Complex32::default(); self.height];
        for x in 0..self.width {
            for (y, value) in column.iter_mut().enumerate() {
                *value = data[y * self.width + x];
            }
            self.columns[direction].process(&mut column);
            for (y, value) in column.iter().enumerate() {
                data[y * self.width + x] = *value;
            }
        }
        data
    }

    pub fn spectrum(&self, gray: &Gray, fixed: &[bool]) -> Vec<Complex32> {
        let mut edges = vec![Complex32::default(); self.width * self.height];
        for y in 0..self.height - 1 {
            for x in 0..self.width - 1 {
                let at = y * self.width + x;
                if fixed[at] || fixed[at + 1] || fixed[at + self.width] {
                    continue;
                }
                let dx = gray.values[at + 1] - gray.values[at];
                let dy = gray.values[at + self.width] - gray.values[at];
                edges[at] = Complex32::new(dx.hypot(dy), 0.0);
            }
        }
        self.run(edges, 0)
    }

    pub fn peaks(&self, from: &[Complex32], to: &[Complex32]) -> Vec<(isize, isize)> {
        const PEAKS: usize = 4;
        let cross = from
            .iter()
            .zip(to)
            .map(|(a, b)| {
                let product = a * b.conj();
                let norm = product.norm();
                if norm > 1e-6 {
                    product / norm
                } else {
                    Complex32::default()
                }
            })
            .collect();
        let surface = self.run(cross, 1);
        let mut order: Vec<usize> = (0..surface.len()).collect();
        let strength = |at: &usize| surface[*at].re;
        order.select_nth_unstable_by(PEAKS, |a, b| strength(b).total_cmp(&strength(a)));
        order.truncate(PEAKS);
        order.sort_by(|a, b| strength(b).total_cmp(&strength(a)).then(a.cmp(b)));
        let signed = |index: usize, length: usize| {
            if index > length / 2 {
                index as isize - length as isize
            } else {
                index as isize
            }
        };
        order
            .into_iter()
            .map(|at| {
                (
                    signed(at % self.width, self.width),
                    signed(at / self.width, self.height),
                )
            })
            .collect()
    }
}
