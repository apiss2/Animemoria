use anyhow::{Result, bail, ensure};

const SAMPLE_BYTES: usize = 4;

pub fn interleave(planes: &[(u32, &[u8])], channels: u8) -> Result<Vec<u8>> {
    let count = usize::from(channels);
    match planes {
        [(found, data)] if *found == u32::from(channels) => {
            ensure!(
                data.len().is_multiple_of(SAMPLE_BYTES * count),
                "truncated audio frame"
            );
            Ok(data.to_vec())
        }
        _ if planes.len() == count && planes.iter().all(|(found, _)| *found == 1) => {
            let length = planes[0].1.len();
            ensure!(
                length.is_multiple_of(SAMPLE_BYTES)
                    && planes.iter().all(|(_, d)| d.len() == length),
                "audio planes differ in length"
            );
            let mut mixed = Vec::with_capacity(length * count);
            for at in (0..length).step_by(SAMPLE_BYTES) {
                for (_, data) in planes {
                    mixed.extend_from_slice(&data[at..at + SAMPLE_BYTES]);
                }
            }
            Ok(mixed)
        }
        _ => bail!("unsupported audio layout: {} buffers", planes.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::interleave;

    #[test]
    fn planar_channels_are_interleaved_sample_by_sample() {
        let left = [1, 1, 1, 1, 2, 2, 2, 2];
        let right = [3, 3, 3, 3, 4, 4, 4, 4];
        let mixed = interleave(&[(1, &left), (1, &right)], 2).unwrap();
        assert_eq!(mixed, [1, 1, 1, 1, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4]);
    }

    #[test]
    fn interleaved_audio_is_kept() {
        let data = [1, 1, 1, 1, 3, 3, 3, 3];
        assert_eq!(interleave(&[(2, &data)], 2).unwrap(), data);
    }

    #[test]
    fn unexpected_layouts_are_rejected() {
        assert!(interleave(&[], 2).is_err());
        assert!(interleave(&[(1, &[0; 4])], 2).is_err());
        assert!(interleave(&[(2, &[0; 4])], 2).is_err());
        assert!(interleave(&[(1, &[0; 4]), (1, &[0; 8])], 2).is_err());
        assert!(interleave(&[(1, &[0; 3]), (1, &[0; 3])], 2).is_err());
    }
}
