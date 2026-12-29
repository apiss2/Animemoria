use anyhow::{Context as _, Result, anyhow, ensure};
use screencapturekit::cv::CVPixelBuffer;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub nv12: Vec<u8>,
}

struct Plane<'a> {
    bytes: &'a [u8],
    row: usize,
    height: usize,
    stride: usize,
}

#[expect(unsafe_code)]
pub fn read(buffer: &CVPixelBuffer) -> Result<Image> {
    let guard = buffer
        .lock_read_only()
        .map_err(|code| anyhow!("pixel buffer lock failed: {code}"))?;
    let (width, height) = (guard.width(), guard.height());
    ensure!(guard.plane_count() == 2, "pixel buffer is not bi-planar");
    ensure!(
        width.is_multiple_of(2) && height.is_multiple_of(2),
        "pixel buffer has odd dimensions"
    );
    let mut nv12 = Vec::new();
    for (index, rows) in [(0, height), (1, height / 2)] {
        ensure!(
            guard.height_of_plane(index) == rows,
            "unexpected plane height"
        );
        let bytes = unsafe { guard.plane_data(index) }.context("plane has no base address")?;
        append_rows(
            &mut nv12,
            Plane {
                bytes,
                row: width,
                height: rows,
                stride: guard.bytes_per_row_of_plane(index),
            },
        )?;
    }
    Ok(Image {
        width: u32::try_from(width)?,
        height: u32::try_from(height)?,
        nv12,
    })
}

fn append_rows(packed: &mut Vec<u8>, plane: Plane) -> Result<()> {
    let Plane {
        bytes,
        row,
        height,
        stride,
    } = plane;
    let length = stride
        .checked_mul(height)
        .context("buffer length overflows")?;
    ensure!(row > 0 && height > 0, "pixel buffer is empty");
    ensure!(
        stride >= row,
        "row stride {stride} is shorter than row {row}"
    );
    ensure!(
        bytes.len() >= length,
        "buffer holds {} bytes, expected {length}",
        bytes.len()
    );
    packed.reserve(row * height);
    for line in bytes[..length].chunks_exact(stride) {
        packed.extend_from_slice(&line[..row]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use super::{Plane, append_rows};

    fn packed(bytes: &[u8], row: usize, height: usize, stride: usize) -> Result<Vec<u8>> {
        let mut packed = Vec::new();
        let plane = Plane {
            bytes,
            row,
            height,
            stride,
        };
        append_rows(&mut packed, plane)?;
        Ok(packed)
    }

    #[test]
    fn padding_is_removed_from_every_row() {
        let slice = [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9];
        assert_eq!(packed(&slice, 4, 2, 6).unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn unpadded_rows_are_copied_as_they_are() {
        let slice = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(packed(&slice, 4, 2, 4).unwrap(), slice);
    }

    #[test]
    fn inconsistent_sizes_are_rejected() {
        assert!(packed(&[0; 8], 8, 1, 4).is_err());
        assert!(packed(&[0; 7], 4, 2, 4).is_err());
        assert!(packed(&[0; 8], 0, 2, 4).is_err());
        assert!(packed(&[0; 8], 4, 0, 4).is_err());
        assert!(packed(&[0; 8], 4, usize::MAX, 4).is_err());
    }
}
