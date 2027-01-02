use std::collections::HashSet;

use crate::WindowInfo;
use crate::surface::{Content, capturable, full_rect, mark, resize_target};

fn content(width: f64, height: f64, content_scale: f64) -> Content {
    Content {
        width,
        height,
        content_scale,
        scale_factor: 2.0,
    }
}

#[test]
fn keeps_a_surface_that_matches_the_window() {
    let shrunk = content(
        633.469_390_869_140_6,
        388.000_001_907_348_63,
        0.989_795_932_2,
    );
    assert_eq!(resize_target((1280, 784), shrunk), None);
    assert_eq!(resize_target((1280, 784), content(639.0, 391.0, 1.0)), None);
}

#[test]
fn follows_a_window_that_grew_or_shrank() {
    let grown = content(640.000_015_4, 378.311_112_0, 0.711_111_128_3);
    assert_eq!(resize_target((1280, 784), grown), Some((1800, 1064)));
    let shrunk = content(400.0, 332.0, 1.0);
    assert_eq!(resize_target((1280, 784), shrunk), Some((800, 664)));
}

#[test]
fn ignores_unusable_frame_information() {
    for scale in [0.0, f64::NAN, -1.0] {
        assert_eq!(resize_target((2, 2), content(100.0, 100.0, scale)), None);
    }
    assert_eq!(resize_target((2, 2), content(0.0, 100.0, 1.0)), None);
    assert_eq!(resize_target((2, 2), content(100.0, 1e9, 1.0)), None);
}

#[test]
fn covers_the_whole_window_in_even_pixels() {
    let rect = full_rect(640.5, 392.0, 2.0).unwrap();
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (0, 0, 1280, 784));
    assert_eq!(full_rect(0.0, 392.0, 2.0), None);
    assert_eq!(full_rect(640.0, 0.4, 2.0), None);
}

fn stale(id: u64, process_id: u32) -> WindowInfo {
    WindowInfo {
        id,
        title: String::new(),
        process_id,
        browser: false,
        active: true,
        audible: true,
    }
}

fn marked(front_to_back: &[u32], audible: &[u32]) -> Vec<(bool, bool)> {
    let mut windows = [stale(7, 70), stale(4, 40)];
    mark(
        &mut windows,
        front_to_back,
        &audible.iter().copied().collect::<HashSet<u32>>(),
    );
    windows
        .iter()
        .map(|window| (window.active, window.audible))
        .collect()
}

#[test]
fn marks_the_frontmost_listed_window_as_active() {
    assert_eq!(marked(&[9, 4, 7], &[]), [(false, false), (true, false)]);
    assert_eq!(marked(&[9], &[]), [(false, false), (false, false)]);
    assert_eq!(marked(&[], &[]), [(false, false), (false, false)]);
}

#[test]
fn marks_the_windows_of_audible_processes() {
    assert_eq!(marked(&[7], &[40, 90]), [(true, false), (false, true)]);
}

#[test]
fn helper_windows_below_a_hundred_and_twenty_points_are_not_capturable() {
    assert!(capturable(0, 120.0, 120.0));
    assert!(capturable(0, 1440.0, 900.0));
    assert!(!capturable(0, 119.9, 900.0));
    assert!(!capturable(0, 900.0, 119.9));
    assert!(!capturable(0, 66.0, 20.0));
    assert!(!capturable(25, 1440.0, 900.0));
}
