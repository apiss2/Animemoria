use std::ops::Range;

use crate::Frame;

const BINS: usize = 4;
const HISTOGRAM_CUT: f64 = 0.6;
const EDGE_CUT: f64 = 0.45;
const COLOR_WITH_EDGE_CUT: f64 = 0.25;

struct Signature {
    colors: [f64; BINS * BINS * BINS],
    edges: f64,
}

fn signature(frame: &Frame) -> Signature {
    let mut colors = [0.0; BINS * BINS * BINS];
    let (mut edges, mut count) = (0.0, 0.0);
    for y in (0..frame.height() - 1).step_by(4) {
        for x in (0..frame.width() - 1).step_by(4) {
            let pixel = frame.pixel(x, y);
            let [r, g, b] = pixel.map(|v| usize::from(v) * BINS / 256);
            colors[(r * BINS + g) * BINS + b] += 1.0;
            let beside = frame.pixel(x + 1, y);
            let below = frame.pixel(x, y + 1);
            let strength: i32 = (0..3)
                .map(|c| {
                    i32::from(pixel[c].abs_diff(beside[c])) + i32::from(pixel[c].abs_diff(below[c]))
                })
                .sum();
            edges += f64::from(u8::from(strength > 60));
            count += 1.0;
        }
    }
    Signature {
        colors: colors.map(|v| v / count),
        edges: edges / count,
    }
}

fn differ(a: &Signature, b: &Signature) -> bool {
    let color: f64 = a
        .colors
        .iter()
        .zip(&b.colors)
        .map(|(a, b)| (a - b).abs())
        .sum::<f64>()
        / 2.0;
    let densest = a.edges.max(b.edges);
    let edge = if densest > 0.02 {
        (a.edges - b.edges).abs() / densest
    } else {
        0.0
    };
    color > HISTOGRAM_CUT || (edge > EDGE_CUT && color > COLOR_WITH_EDGE_CUT)
}

pub fn is_cut(before: &Frame, after: &Frame) -> bool {
    differ(&signature(before), &signature(after))
}

pub fn segments(frames: impl IntoIterator<Item = Frame>) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let (mut start, mut count, mut moving) = (0, 0, false);
    let mut previous: Option<(Frame, Signature)> = None;
    for frame in frames {
        let signature = signature(&frame);
        if let Some((before, known)) = &previous {
            if differ(known, &signature) {
                if moving {
                    found.push(start..count);
                }
                (start, moving) = (count, false);
            } else {
                moving |= before.differs_from(&frame);
            }
        }
        previous = Some((frame, signature));
        count += 1;
    }
    if moving {
        found.push(start..count);
    }
    found
}
