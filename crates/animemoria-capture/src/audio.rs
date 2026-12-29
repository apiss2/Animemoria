use thiserror::Error;

const SAMPLE_BYTES: usize = 4;

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    #[error("audio buffers do not match the channel layout")]
    Audio,
    #[error("plane does not match its row layout")]
    Plane,
}

pub fn interleave(planes: &[(u32, &[u8])], channels: u8) -> Result<Vec<u8>, LayoutError> {
    let count = usize::from(channels);
    match planes {
        [(found, data)] if *found == u32::from(channels) => data
            .len()
            .is_multiple_of(SAMPLE_BYTES * count.max(1))
            .then(|| data.to_vec())
            .ok_or(LayoutError::Audio),
        _ => planar(planes, count),
    }
}

fn planar(planes: &[(u32, &[u8])], count: usize) -> Result<Vec<u8>, LayoutError> {
    let length = planes.first().map_or(0, |(_, data)| data.len());
    let uniform = planes.len() == count
        && length.is_multiple_of(SAMPLE_BYTES)
        && planes
            .iter()
            .all(|(n, data)| *n == 1 && data.len() == length);
    if count == 0 || !uniform {
        return Err(LayoutError::Audio);
    }
    let mut mixed = Vec::with_capacity(length * count);
    for at in (0..length).step_by(SAMPLE_BYTES) {
        for (_, data) in planes {
            mixed.extend_from_slice(&data[at..at + SAMPLE_BYTES]);
        }
    }
    Ok(mixed)
}
