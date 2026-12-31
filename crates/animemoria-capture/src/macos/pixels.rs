use screencapturekit::cv::{CVPixelBuffer, CVPixelBufferLockGuard};

use super::platform;
use crate::{CaptureError, Plane, pack_rows};

pub fn size(buffer: &CVPixelBuffer) -> Result<(u32, u32), CaptureError> {
    let width = u32::try_from(buffer.width()).map_err(platform)?;
    let height = u32::try_from(buffer.height()).map_err(platform)?;
    Ok((width, height))
}

#[expect(unsafe_code)]
pub fn read(buffer: &CVPixelBuffer) -> Result<Vec<u8>, CaptureError> {
    let guard = buffer
        .lock_read_only()
        .map_err(|code| platform(format!("pixel buffer lock failed: {code}")))?;
    let mut packed = Vec::new();
    for (index, rows) in planes(&guard)?.into_iter().enumerate() {
        let bytes = unsafe { guard.plane_data(index) };
        append(
            &mut packed,
            bytes,
            guard.bytes_per_row_of_plane(index),
            (guard.width(), rows),
        )?;
    }
    Ok(packed)
}

fn append(
    packed: &mut Vec<u8>,
    bytes: Option<&[u8]>,
    stride: usize,
    (row, height): (usize, usize),
) -> Result<(), CaptureError> {
    let plane = Plane {
        bytes: bytes.ok_or_else(|| platform("plane has no base address"))?,
        row,
        height,
        stride,
    };
    pack_rows(packed, plane).map_err(platform)
}

fn planes(guard: &CVPixelBufferLockGuard<'_>) -> Result<[usize; 2], CaptureError> {
    let (width, height) = (guard.width(), guard.height());
    let rows = [height, height / 2];
    let shaped = guard.plane_count() == rows.len()
        && (width | height).is_multiple_of(2)
        && (0..rows.len()).all(|index| guard.height_of_plane(index) == rows[index]);
    shaped
        .then_some(rows)
        .ok_or_else(|| platform("pixel buffer is not even-sized bi-planar"))
}
