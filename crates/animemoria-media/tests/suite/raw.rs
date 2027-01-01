use std::time::Duration;

use animemoria_media::{PixelLayout, RawFrame, RawFrameRing, read_candidates};

const PIXELS: usize = 64 * 4;
const HALF: Duration = Duration::from_millis(500);

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn frame(at: u64, shade: u8) -> RawFrame {
    RawFrame {
        at: ms(at),
        width: 8,
        height: 8,
        layout: PixelLayout::Bgra,
        pixels: vec![shade; PIXELS].into(),
    }
}

fn filled(frames: impl IntoIterator<Item = (u64, u8)>) -> RawFrameRing {
    let mut ring = RawFrameRing::new();
    for (at, shade) in frames {
        ring.push(frame(at, shade));
    }
    ring
}

fn times(frames: &[&RawFrame]) -> Vec<u128> {
    frames.iter().map(|f| f.at.as_millis()).collect()
}

fn selected(ring: &RawFrameRing, pressed: u64, delay: u64) -> u128 {
    ring.select(ms(pressed), ms(delay)).unwrap().at.as_millis()
}

#[test]
fn keeps_one_second_plus_the_frame_on_screen_at_its_start() {
    let ring = filled((0..30).map(|i| (i * 100, (i % 2 * 100) as u8)));
    assert_eq!(ring.len(), 11);
    assert_eq!(selected(&ring, 0, 0), 1900);
}

#[test]
fn keeps_as_long_as_it_is_told_to() {
    let mut ring = RawFrameRing::new();
    ring.retain(ms(2_000));
    for index in 0..60 {
        ring.push(frame(index * 100, (index % 2 * 100) as u8));
    }
    assert_eq!(ring.len(), 21);
    ring.retain(ms(1_000));
    assert_eq!((ring.len(), ring.byte_len()), (11, 11 * PIXELS));
    ring.clear();
    assert_eq!((ring.len(), ring.byte_len()), (0, 0));
    for index in 0..60 {
        ring.push(frame(index * 100, (index % 2 * 100) as u8));
    }
    assert_eq!(ring.len(), 11);
}

#[test]
fn spaces_frames_a_thirtieth_of_a_second_apart() {
    let ring = filled((0..61).map(|i| (i * 1000 / 60, (i % 3 * 100) as u8)));
    assert_eq!(ring.len(), 31);
    assert_eq!(selected(&ring, 1_000, 0), 1_000);
}

#[test]
fn always_holds_the_newest_picture_even_when_it_came_too_soon() {
    let mut ring = filled([(0, 10), (100, 100), (110, 200)]);
    assert_eq!(selected(&ring, 500, 0), 110);
    ring.push(frame(115, 10));
    assert_eq!((ring.len(), selected(&ring, 500, 0)), (3, 115));
    ring.push(frame(120, 100));
    assert_eq!((ring.len(), selected(&ring, 500, 0)), (2, 100));
}

#[test]
fn keeps_a_still_frame_that_is_older_than_the_retention() {
    let ring = filled([(0, 10), (5_000, 100)]);
    assert_eq!(ring.len(), 2);
    assert_eq!(selected(&ring, 4_000, 150), 0);
}

#[test]
fn ignores_frames_that_go_back_in_time() {
    let ring = filled([(100, 10), (50, 100)]);
    assert_eq!(ring.len(), 1);
}

#[test]
fn selects_the_frame_on_screen_before_the_delay() {
    let ring = filled([(0, 10), (100, 40), (200, 70), (300, 100)]);
    assert_eq!(selected(&ring, 350, 150), 200);
    assert_eq!(selected(&ring, 350, 50), 300);
    assert_eq!(selected(&ring, 250, 150), 100);
    assert_eq!(selected(&ring, 10, 150), 0);
    assert!(RawFrameRing::new().select(ms(0), ms(0)).is_none());
    assert!(RawFrameRing::new().candidates(ms(0), HALF).is_empty());
    assert!(RawFrameRing::new().is_empty());
}

#[test]
fn offers_distinct_frames_around_the_selection() {
    let ring = filled([(0, 10), (100, 10), (200, 90), (300, 93), (400, 160)]);
    assert_eq!(times(&ring.candidates(ms(200), HALF)), [0, 200, 400]);
}

#[test]
fn offers_only_frames_within_half_a_second() {
    let ring = filled((0..11).map(|i| (i * 100, (i * 20) as u8)));
    assert_eq!(
        times(&ring.candidates(ms(850), HALF)),
        [300, 400, 500, 600, 700, 800, 900, 1000]
    );
}

#[test]
fn offers_more_frames_for_a_wider_window_up_to_sixty() {
    let mut ring = RawFrameRing::new();
    ring.retain(ms(8_000));
    for index in 0..200 {
        ring.push(frame(index * 40, (index % 2 * 100) as u8));
    }
    for (half, most) in [(500, 16), (1_000, 32), (2_000, 60), (3_000, 60)] {
        let chosen = times(&ring.candidates(ms(4_000), ms(half)));
        assert_eq!(chosen.len(), most, "{half}");
        assert!(chosen.contains(&4_000));
        let reach = u128::from(half);
        assert!(chosen.iter().all(|at| at.abs_diff(4_000) <= reach + 40));
    }
}

#[test]
fn a_change_in_a_tiny_part_of_the_picture_is_ignored_but_a_small_one_is_not() {
    let picture = |changed: usize, at: u64| {
        let mut pixels = vec![0_u8; 40_000];
        pixels[..changed].fill(200);
        RawFrame {
            at: ms(at),
            width: 100,
            height: 100,
            layout: PixelLayout::Bgra,
            pixels: pixels.into(),
        }
    };
    let count = |changed| {
        let mut ring = RawFrameRing::new();
        ring.push(picture(0, 0));
        ring.push(picture(changed, 100));
        ring.candidates(ms(100), HALF).len()
    };
    assert_eq!(count(40), 1);
    assert_eq!(count(400), 2);
}

#[test]
fn a_new_size_is_a_distinct_frame() {
    let mut ring = filled([(0, 1)]);
    ring.push(RawFrame {
        width: 16,
        height: 4,
        ..frame(100, 1)
    });
    assert_eq!(ring.candidates(ms(100), HALF).len(), 2);
}

fn nv12(at: u64, luma: u8, chroma: u8) -> RawFrame {
    let mut pixels = vec![luma; 100 * 100];
    pixels.resize(100 * 100 * 3 / 2, chroma);
    RawFrame {
        at: ms(at),
        width: 100,
        height: 100,
        layout: PixelLayout::Nv12,
        pixels: pixels.into(),
    }
}

#[test]
fn a_change_in_either_plane_of_nv12_is_a_distinct_picture() {
    let count = |second: RawFrame| {
        let mut ring = RawFrameRing::new();
        ring.push(nv12(0, 100, 128));
        ring.push(second);
        ring.candidates(ms(100), HALF).len()
    };
    assert_eq!(count(nv12(100, 103, 128)), 1);
    assert_eq!(count(nv12(100, 160, 128)), 2);
    assert_eq!(count(nv12(100, 100, 200)), 2);
}

#[test]
fn stores_a_repeated_picture_once() {
    let ring = filled([(0, 10), (16, 10), (33, 10), (50, 100), (66, 100)]);
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.byte_len(), 2 * PIXELS);
    assert_eq!(selected(&ring, 40, 0), 0);
    assert_eq!(selected(&ring, 70, 0), 50);
}

fn full_of_changing_pictures(width: u32, height: u32, seconds: u64) -> RawFrameRing {
    let size = (width * height * 3 / 2) as usize;
    let pictures: [std::sync::Arc<[u8]>; 3] = [0, 100, 200].map(|shade| vec![shade; size].into());
    let mut ring = RawFrameRing::new();
    ring.retain(Duration::from_secs(seconds));
    for index in 0..seconds * 60 + 60 {
        ring.push(RawFrame {
            at: Duration::from_micros(index * 16_667),
            width,
            height,
            layout: PixelLayout::Nv12,
            pixels: pictures[(index % 3) as usize].clone(),
        });
    }
    ring
}

#[test]
fn a_second_of_1080p60_stays_under_200_megabytes() {
    let ring = full_of_changing_pictures(1920, 1080, 1);
    assert!((30..=33).contains(&ring.len()), "{}", ring.len());
    assert!(ring.byte_len() <= 200_000_000, "{}", ring.byte_len());
}

#[test]
fn long_windows_and_large_pictures_are_bounded_by_400_megabytes() {
    for (width, height, seconds) in [(1920, 1080, 7), (1920, 1200, 7), (3840, 2160, 3)] {
        let ring = full_of_changing_pictures(width, height, seconds);
        let one = (width * height * 3 / 2) as usize;
        assert!(ring.byte_len() <= 400_000_000, "{}", ring.byte_len());
        assert!(ring.byte_len() + one > 400_000_000, "{}", ring.byte_len());
    }
}

#[test]
fn refuses_candidates_whose_list_points_past_its_frames() {
    let folder = tempfile::tempdir().unwrap();
    let manifest = r#"{"selected":0,"region":[0,0,2,2],"frames":[]}"#;
    std::fs::write(folder.path().join("candidates.json"), manifest).unwrap();
    assert!(read_candidates(folder.path()).is_err());
    let manifest = r#"{"selected":0,"region":[0,0,2,2],"frames":[
        {"file":"gone.nv12","offset_micros":0,"width":2,"height":2}]}"#;
    std::fs::write(folder.path().join("candidates.json"), manifest).unwrap();
    assert!(read_candidates(folder.path()).is_err());
}
