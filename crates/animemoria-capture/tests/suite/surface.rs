use animemoria_capture::{Content, frontmost, full_rect, resize_target};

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

#[test]
fn picks_the_first_listed_candidate_from_the_front() {
    assert_eq!(frontmost(&[9, 4, 7], &[7, 4]), Some(4));
    assert_eq!(frontmost(&[9], &[7]), None);
    assert_eq!(frontmost(&[], &[7]), None);
}
