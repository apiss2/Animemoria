use crate::stitch::{Frame, Panorama};

pub(crate) fn median(frames: &[&Frame], positions: &[(i64, i64)], fixed: &[bool]) -> Panorama {
    let (frame_width, frame_height) = (frames[0].width() as i64, frames[0].height() as i64);
    let left = positions.iter().map(|p| p.0).min().unwrap_or(0);
    let top = positions.iter().map(|p| p.1).min().unwrap_or(0);
    let width = positions.iter().map(|p| p.0).max().unwrap_or(0) - left + frame_width;
    let height = positions.iter().map(|p| p.1).max().unwrap_or(0) - top + frame_height;
    let mut luma = Vec::with_capacity((width * height) as usize);
    let mut covered = Vec::with_capacity(luma.capacity());
    let mut clean = Vec::with_capacity(frames.len());
    let mut overlaid = Vec::with_capacity(frames.len());
    for y in top..top + height {
        for x in left..left + width {
            clean.clear();
            overlaid.clear();
            for (frame, position) in frames.iter().zip(positions) {
                let (local_x, local_y) = (x - position.0, y - position.1);
                if (0..frame_width).contains(&local_x) && (0..frame_height).contains(&local_y) {
                    let at = (local_y * frame_width + local_x) as usize;
                    let samples = if fixed[at] { &mut overlaid } else { &mut clean };
                    samples.push(frame.luma()[at]);
                }
            }
            let samples = if clean.is_empty() {
                &mut overlaid
            } else {
                &mut clean
            };
            samples.sort_unstable();
            covered.push(!samples.is_empty());
            luma.push(samples.get(samples.len() / 2).copied().unwrap_or(0));
        }
    }
    Panorama {
        width: width as usize,
        height: height as usize,
        luma,
        covered,
    }
}
