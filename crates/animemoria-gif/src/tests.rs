use std::time::Duration;

use crate::frames::{Frame, dedupe, delays, ping_pong};
use crate::plan::Attempt;

fn picture(changed: usize) -> Frame {
    let mut rgba = vec![0; 100 * 100 * 4];
    for pixel in rgba.as_chunks_mut::<4>().0.iter_mut().take(changed) {
        pixel[0] = 200;
    }
    Frame {
        rgba,
        shown: Duration::from_millis(40),
    }
}

#[test]
fn repeated_pictures_are_shown_longer_instead_of_stored_again() {
    let mut frames = Vec::new();
    for changed in [0, 0, 2, 3, 3] {
        dedupe(&mut frames, picture(changed));
    }
    let shown: Vec<_> = frames.iter().map(|f| f.shown.as_millis()).collect();
    assert_eq!(shown, [120, 80]);
}

#[test]
fn ping_pong_returns_without_repeating_the_ends() {
    let frames: Vec<_> = (0..4).map(picture).collect();
    assert_eq!(ping_pong(frames).len(), 6);
    assert_eq!(ping_pong((0..2).map(picture).collect()).len(), 2);
}

#[test]
fn each_smaller_attempt_gives_up_one_thing_until_nothing_is_left() {
    let mut attempt = Attempt::first(640);
    let mut steps = vec![attempt];
    while let Some(next) = attempt.smaller(10_000_000, 1_000_000) {
        attempt = next;
        steps.push(attempt);
    }
    assert_eq!(steps[1].colors, 128);
    assert!(steps[2].width < 640);
    let last = steps.last().unwrap();
    assert_eq!((last.width, last.fps, last.colors), (240, 8, 64));
    assert!(steps.len() <= 8);
}

fn spans(numerator: u64, denominator: u64, count: u64) -> Vec<Duration> {
    let at = |index: u64| Duration::from_nanos(index * 1_000_000_000 * denominator / numerator);
    (0..count).map(|index| at(index + 1) - at(index)).collect()
}

#[test]
fn delays_carry_the_rounding_error_to_keep_the_speed() {
    for (numerator, denominator) in [(24, 1), (24_000, 1001), (30, 1)] {
        let shown = spans(numerator, denominator, 360);
        let wanted: f64 = shown.iter().map(Duration::as_secs_f64).sum();
        let delays = delays(&shown);
        let given = delays.iter().map(|d| f64::from(*d)).sum::<f64>() / 100.0;
        assert!(
            (given - wanted).abs() / wanted < 0.001,
            "{numerator}/{denominator} {given} {wanted}"
        );
        assert!(delays.iter().all(|delay| (3..=5).contains(delay)));
    }
}

#[test]
fn delays_are_never_shorter_than_two_hundredths() {
    let short = [Duration::from_millis(5); 4];
    assert_eq!(delays(&short), [2, 2, 2, 2]);
    let mixed = [5, 5, 100].map(Duration::from_millis);
    assert_eq!(delays(&mixed), [2, 2, 7]);
    assert_eq!(delays(&[Duration::from_secs(1000)]), [u16::MAX]);
    assert!(delays(&[]).is_empty());
}
