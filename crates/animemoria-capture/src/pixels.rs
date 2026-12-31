use crate::LayoutError;

#[derive(Debug, Clone, Copy)]
pub struct Plane<'a> {
    pub bytes: &'a [u8],
    pub row: usize,
    pub height: usize,
    pub stride: usize,
}

pub fn pack_rows(packed: &mut Vec<u8>, plane: Plane<'_>) -> Result<(), LayoutError> {
    let Plane {
        bytes,
        row,
        height,
        stride,
    } = plane;
    let length = stride
        .checked_mul(height)
        .filter(|&length| length <= bytes.len())
        .ok_or(LayoutError::Plane)?;
    if row == 0 || height == 0 || stride < row {
        return Err(LayoutError::Plane);
    }
    packed.reserve(row * height);
    for line in bytes[..length].chunks_exact(stride) {
        packed.extend_from_slice(&line[..row]);
    }
    Ok(())
}
