use rayon::prelude::*;

use crate::Frame;

pub(crate) fn fixed(frames: &[&Frame]) -> Vec<bool> {
    const FIXED_RANGE_MAX: u8 = 10;
    const BORDER_LEVEL_MAX: u8 = 24;
    let (width, height) = (frames[0].width(), frames[0].height());
    let mut low = frames[0].rgb().to_vec();
    let mut high = low.clone();
    low.par_chunks_mut(width * 3)
        .zip(high.par_chunks_mut(width * 3))
        .enumerate()
        .for_each(|(row, (low, high))| {
            for frame in &frames[1..] {
                let seen = &frame.rgb()[row * width * 3..];
                for ((low, high), value) in low.iter_mut().zip(high.iter_mut()).zip(seen) {
                    *low = (*low).min(*value);
                    *high = (*high).max(*value);
                }
            }
        });
    let still: Vec<bool> = low
        .as_chunks::<3>()
        .0
        .iter()
        .zip(high.as_chunks::<3>().0)
        .map(|(low, high)| low.iter().zip(high).all(|(l, h)| h - l <= FIXED_RANGE_MAX))
        .collect();
    let dark: Vec<bool> = high
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| p.iter().all(|v| *v <= BORDER_LEVEL_MAX))
        .collect();
    let dark_row = |y: usize| (0..width).all(|x| dark[y * width + x]);
    let dark_column = |x: usize| (0..height).all(|y| dark[y * width + x]);
    let top = (0..height).take_while(|y| dark_row(*y)).count();
    let bottom = height - (0..height).rev().take_while(|y| dark_row(*y)).count();
    let left = (0..width).take_while(|x| dark_column(*x)).count();
    let right = width - (0..width).rev().take_while(|x| dark_column(*x)).count();
    let still = grown(&still, width, 3);
    (0..width * height)
        .into_par_iter()
        .map(|at| {
            let (x, y) = (at % width, at / width);
            let bordered = y < top || y >= bottom || x < left || x >= right;
            still[at] || bordered
        })
        .collect()
}

pub(crate) fn grown(marked: &[bool], width: usize, fringe: usize) -> Vec<bool> {
    let along = |marked: &[bool], step: usize, length: usize| -> Vec<bool> {
        (0..marked.len())
            .into_par_iter()
            .map(|at| {
                let position = at / step % length;
                let start = at - position.min(fringe) * step;
                let end = at + (length - 1 - position).min(fringe) * step;
                (start..=end).step_by(step).any(|near| marked[near])
            })
            .collect()
    };
    let across = along(marked, 1, width);
    along(&across, width, marked.len() / width)
}
