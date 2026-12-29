use std::time::Duration;

const CHANGED_LEVEL: u8 = 24;
const CHANGED_PER_PIXELS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub rgba: Vec<u8>,
    pub shown: Duration,
}

pub fn dedupe(frames: &mut Vec<Frame>, next: Frame) {
    match frames.last_mut() {
        Some(last) if same_picture(&last.rgba, &next.rgba) => last.shown += next.shown,
        _ => frames.push(next),
    }
}

fn same_picture(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let allowed = left.len() / 4 / CHANGED_PER_PIXELS;
    let changed = left
        .as_chunks::<4>()
        .0
        .iter()
        .zip(right.as_chunks::<4>().0)
        .filter(|(a, b)| {
            a.iter()
                .zip(*b)
                .any(|(x, y)| x.abs_diff(*y) > CHANGED_LEVEL)
        })
        .take(allowed + 1)
        .count();
    changed <= allowed
}

pub fn ping_pong(mut frames: Vec<Frame>) -> Vec<Frame> {
    let back: Vec<Frame> = match frames.len() {
        0..=2 => Vec::new(),
        length => frames[1..length - 1].iter().rev().cloned().collect(),
    };
    frames.extend(back);
    frames
}
