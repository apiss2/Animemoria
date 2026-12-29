use std::time::Duration;

use animemoria_media::{RawFrame, RawFrameRing};

const PIXELS: usize = 64 * 4;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn frame(at: u64, shade: u8) -> RawFrame {
    RawFrame {
        at: ms(at),
        width: 8,
        height: 8,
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
    let ring = filled((0..30).map(|i| (i * 100, 0)));
    assert_eq!(ring.len(), 11);
    assert_eq!(selected(&ring, 0, 0), 1900);
}

#[test]
fn keeps_half_the_time_for_large_frames() {
    let mut ring = RawFrameRing::new();
    for index in 0..30 {
        ring.push(RawFrame {
            width: 3840,
            height: 2160,
            ..frame(index * 100, 0)
        });
    }
    assert_eq!(ring.len(), 6);
}

#[test]
fn keeps_a_still_frame_that_is_older_than_the_retention() {
    let ring = filled([(0, 1), (5_000, 2)]);
    assert_eq!(ring.len(), 2);
    assert_eq!(selected(&ring, 4_000, 150), 0);
}

#[test]
fn ignores_frames_that_go_back_in_time() {
    let ring = filled([(100, 1), (50, 2)]);
    assert_eq!(ring.len(), 1);
}

#[test]
fn selects_the_frame_on_screen_before_the_delay() {
    let ring = filled([(0, 1), (100, 2), (200, 3), (300, 4)]);
    assert_eq!(selected(&ring, 350, 150), 200);
    assert_eq!(selected(&ring, 350, 50), 300);
    assert_eq!(selected(&ring, 250, 150), 100);
    assert_eq!(selected(&ring, 10, 150), 0);
    assert!(RawFrameRing::new().select(ms(0), ms(0)).is_none());
    assert!(RawFrameRing::new().candidates(ms(0)).is_empty());
    assert!(RawFrameRing::new().is_empty());
}

#[test]
fn offers_distinct_frames_around_the_selection() {
    let ring = filled([(0, 10), (100, 10), (200, 90), (300, 93), (400, 160)]);
    assert_eq!(times(&ring.candidates(ms(200))), [0, 200, 400]);
}

#[test]
fn offers_only_frames_within_half_a_second() {
    let ring = filled((0..11).map(|i| (i * 100, (i * 20) as u8)));
    assert_eq!(
        times(&ring.candidates(ms(850))),
        [300, 400, 500, 600, 700, 800, 900, 1000]
    );
}

#[test]
fn offers_at_most_fifteen_frames_closest_to_the_selection() {
    let ring = filled((0..40).map(|i| (i * 20, (i * 20 % 250) as u8)));
    let chosen = times(&ring.candidates(ms(400)));
    assert_eq!(chosen.len(), 15);
    assert!(chosen.contains(&400));
    assert_eq!((chosen[0], chosen[14]), (260, 540));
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
            pixels: pixels.into(),
        }
    };
    let count = |changed| {
        let mut ring = RawFrameRing::new();
        ring.push(picture(0, 0));
        ring.push(picture(changed, 100));
        ring.candidates(ms(100)).len()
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
    assert_eq!(ring.candidates(ms(100)).len(), 2);
}
