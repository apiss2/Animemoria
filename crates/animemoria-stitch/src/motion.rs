use rustfft::{FftPlanner, num_complex::Complex32};

use crate::stitch::Frame;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shift {
    pub dx: f32,
    pub dy: f32,
    pub confidence: f32,
}

pub(crate) fn estimate(from: &Frame, to: &Frame, fixed: &[bool]) -> Shift {
    let (width, height) = (from.width(), from.height());
    let mut planner = FftPlanner::new();
    let a = transform(&mut planner, gradient(from, fixed), width, height, false);
    let b = transform(&mut planner, gradient(to, fixed), width, height, false);
    let cross = a
        .iter()
        .zip(&b)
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
    let surface = transform(&mut planner, cross, width, height, true);
    let value = |x: usize, y: usize| surface[y * width + x].re / (width * height) as f32;
    let (mut peak_x, mut peak_y) = (0, 0);
    for y in 0..height {
        for x in 0..width {
            if value(x, y) > value(peak_x, peak_y) {
                (peak_x, peak_y) = (x, y);
            }
        }
    }
    let peak = value(peak_x, peak_y);
    let refine = |before: f32, after: f32| {
        let side = before.max(after);
        let ratio = side.max(0.0) / (side.max(0.0) + peak).max(f32::EPSILON);
        if after >= before { ratio } else { -ratio }
    };
    let dx = refine(
        value((peak_x + width - 1) % width, peak_y),
        value((peak_x + 1) % width, peak_y),
    );
    let dy = refine(
        value(peak_x, (peak_y + height - 1) % height),
        value(peak_x, (peak_y + 1) % height),
    );
    let signed = |index: usize, length: usize| {
        if index > length / 2 {
            index as f32 - length as f32
        } else {
            index as f32
        }
    };
    let (dx, dy) = (signed(peak_x, width) + dx, signed(peak_y, height) + dy);
    let confidence = agreement(from, to, fixed, (dx.round() as isize, dy.round() as isize));
    Shift { dx, dy, confidence }
}

fn agreement(from: &Frame, to: &Frame, fixed: &[bool], offset: (isize, isize)) -> f32 {
    let (width, height) = (from.width() as isize, from.height() as isize);
    let pairs: Vec<(f64, f64)> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let (source_x, source_y) = (x + offset.0, y + offset.1);
            if !(0..width).contains(&source_x) || !(0..height).contains(&source_y) {
                return None;
            }
            let at = (y * width + x) as usize;
            let source = (source_y * width + source_x) as usize;
            (!fixed[at] && !fixed[source])
                .then(|| (f64::from(from.luma()[source]), f64::from(to.luma()[at])))
        })
        .collect();
    let count = pairs.len() as f64;
    let (sum_a, sum_b) = pairs
        .iter()
        .fold((0.0, 0.0), |sum, pair| (sum.0 + pair.0, sum.1 + pair.1));
    let (mean_a, mean_b) = (sum_a / count, sum_b / count);
    let (mut covariance, mut variance_a, mut variance_b) = (0.0, 0.0, 0.0);
    for (a, b) in pairs {
        covariance += (a - mean_a) * (b - mean_b);
        variance_a += (a - mean_a).powi(2);
        variance_b += (b - mean_b).powi(2);
    }
    let scale = (variance_a * variance_b).sqrt();
    if scale > 0.0 {
        (covariance / scale) as f32
    } else {
        0.0
    }
}

fn gradient(frame: &Frame, fixed: &[bool]) -> Vec<Complex32> {
    let (width, height) = (frame.width(), frame.height());
    let luma = frame.luma();
    let mut output = vec![Complex32::default(); width * height];
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            let at = y * width + x;
            if fixed[at] || fixed[at + 1] || fixed[at + width] {
                continue;
            }
            let dx = f32::from(luma[at + 1]) - f32::from(luma[at]);
            let dy = f32::from(luma[at + width]) - f32::from(luma[at]);
            output[at] = Complex32::new(dx.hypot(dy), 0.0);
        }
    }
    output
}

fn transform(
    planner: &mut FftPlanner<f32>,
    mut data: Vec<Complex32>,
    width: usize,
    height: usize,
    inverse: bool,
) -> Vec<Complex32> {
    let mut plan = |length| {
        if inverse {
            planner.plan_fft_inverse(length)
        } else {
            planner.plan_fft_forward(length)
        }
    };
    let rows = plan(width);
    let columns = plan(height);
    rows.process(&mut data);
    let mut column = vec![Complex32::default(); height];
    for x in 0..width {
        for y in 0..height {
            column[y] = data[y * width + x];
        }
        columns.process(&mut column);
        for y in 0..height {
            data[y * width + x] = column[y];
        }
    }
    data
}
