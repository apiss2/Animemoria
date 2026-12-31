use std::path::Path;
use std::time::Duration;

use animemoria_core::PixelRect;
use animemoria_media::{MediaError, PixelLayout, RawFrame, rgb, write_png};

fn frame(width: u32, height: u32, luma: &[u8], chroma: &[u8]) -> RawFrame {
    RawFrame {
        at: Duration::ZERO,
        width,
        height,
        layout: PixelLayout::Nv12,
        pixels: [luma, chroma].concat().into(),
    }
}

fn region(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn solid([y, u, v]: [u8; 3]) -> Vec<u8> {
    rgb(&frame(2, 2, &[y; 4], &[u, v]), region(0, 0, 1, 1)).unwrap()
}

fn read(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    (info.width, info.height, pixels)
}

#[test]
fn converts_bt709_limited_range_colours() {
    let expected = [
        ([16, 128, 128], [0, 0, 0]),
        ([235, 128, 128], [255, 255, 255]),
        ([63, 102, 240], [255, 0, 0]),
        ([173, 42, 26], [0, 255, 0]),
        ([32, 240, 118], [0, 0, 255]),
        ([126, 128, 128], [128, 128, 128]),
    ];
    for (yuv, colour) in expected {
        let found = solid(yuv);
        let close = found.iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(close, "{yuv:?}: {found:?}");
    }
}

#[test]
fn values_outside_the_limited_range_are_clamped() {
    assert_eq!(solid([0, 128, 128]), [0, 0, 0]);
    assert_eq!(solid([255, 128, 128]), [255, 255, 255]);
}

#[test]
fn cuts_the_region_with_the_colour_of_each_block() {
    let luma = [16, 16, 235, 235, 16, 16, 235, 235];
    let source = frame(4, 2, &luma, &[128; 4]);
    let cut = rgb(&source, region(1, 1, 2, 1)).unwrap();
    assert_eq!(cut, [0, 0, 0, 255, 255, 255]);
}

#[test]
fn saves_the_region_as_a_png_without_leaving_a_partial_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("still.png");
    let source = frame(4, 4, &[235; 16], &[128; 8]);
    let cut = rgb(&source, region(1, 0, 3, 2)).unwrap();
    write_png(&cut, 3, 2, &path).unwrap();
    assert_eq!(read(&path), (3, 2, vec![255; 18]));
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn rejects_regions_and_frames_that_cannot_be_converted() {
    let source = frame(4, 4, &[0; 16], &[128; 8]);
    for outside in [region(0, 0, 0, 1), region(3, 0, 2, 1), region(0, 4, 1, 1)] {
        let result = rgb(&source, outside);
        assert!(
            matches!(result, Err(MediaError::InvalidCrop)),
            "{outside:?}"
        );
    }
    let whole = region(0, 0, 1, 1);
    let bgra = RawFrame {
        layout: PixelLayout::Bgra,
        ..source.clone()
    };
    let short = frame(4, 4, &[0; 16], &[128; 4]);
    let odd = frame(3, 2, &[0; 6], &[128; 3]);
    for broken in [bgra, short, odd] {
        let result = rgb(&broken, whole);
        assert!(matches!(result, Err(MediaError::InvalidFrame)));
    }
}

#[test]
fn reports_a_destination_that_cannot_be_written() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing").join("still.png");
    let result = write_png(&[0; 12], 2, 2, &missing);
    assert!(matches!(result, Err(MediaError::Io(_))));
}
