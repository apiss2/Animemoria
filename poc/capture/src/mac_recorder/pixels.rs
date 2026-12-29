use anyhow::{Context as _, Result, anyhow, ensure};
use screencapturekit::cv::CVPixelBuffer;

const BYTES_PER_PIXEL: usize = 4;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[expect(unsafe_code)]
pub fn read(buffer: &CVPixelBuffer) -> Result<Image> {
    let guard = buffer
        .lock_read_only()
        .map_err(|code| anyhow!("pixel buffer lock failed: {code}"))?;
    ensure!(guard.plane_count() == 0, "pixel buffer is planar");
    let (width, height) = (guard.width(), guard.height());
    let slice = unsafe { guard.as_slice() }.context("pixel buffer has no base address")?;
    Ok(Image {
        width: u32::try_from(width)?,
        height: u32::try_from(height)?,
        bgra: without_padding(slice, width, height, guard.bytes_per_row())?,
    })
}

fn without_padding(slice: &[u8], width: usize, height: usize, stride: usize) -> Result<Vec<u8>> {
    let row = width
        .checked_mul(BYTES_PER_PIXEL)
        .context("row length overflows")?;
    let length = stride
        .checked_mul(height)
        .context("buffer length overflows")?;
    ensure!(row > 0 && height > 0, "pixel buffer is empty");
    ensure!(
        stride >= row,
        "row stride {stride} is shorter than row {row}"
    );
    ensure!(
        slice.len() >= length,
        "buffer holds {} bytes, expected {length}",
        slice.len()
    );
    let mut packed = Vec::with_capacity(row * height);
    for line in slice[..length].chunks_exact(stride) {
        packed.extend_from_slice(&line[..row]);
    }
    Ok(packed)
}

#[cfg(test)]
mod tests {
    use super::without_padding;

    #[test]
    fn padding_is_removed_from_every_row() {
        let slice = [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9];
        let packed = without_padding(&slice, 1, 2, 6).unwrap();
        assert_eq!(packed, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn unpadded_rows_are_copied_as_they_are() {
        let slice = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(without_padding(&slice, 1, 2, 4).unwrap(), slice);
    }

    #[test]
    fn inconsistent_sizes_are_rejected() {
        assert!(without_padding(&[0; 8], 2, 1, 4).is_err());
        assert!(without_padding(&[0; 7], 1, 2, 4).is_err());
        assert!(without_padding(&[0; 8], 0, 2, 4).is_err());
        assert!(without_padding(&[0; 8], 1, 0, 4).is_err());
        assert!(without_padding(&[0; 8], usize::MAX, 1, 4).is_err());
    }
}
