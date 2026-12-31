use animemoria_core::{
    AspectMode, FramingError, NormRect, PixelRect, Size, VideoElement, crop, detect_content,
    video_content_rect, viewport_origin,
};

const fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

const fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

const WINDOW: Size = size(2000, 1200);

#[test]
fn auto_snaps_only_within_two_percent() {
    let cases = [
        (rect(0, 0, 1920, 1090), rect(0, 5, 1920, 1080)),
        (rect(10, 20, 1450, 1080), rect(15, 20, 1440, 1080)),
        (rect(0, 0, 1920, 1125), rect(0, 0, 1920, 1125)),
        (rect(0, 0, 1920, 804), rect(0, 0, 1920, 804)),
    ];
    for (video, expected) in cases {
        assert_eq!(crop(WINDOW, video, AspectMode::Auto), Ok(expected));
    }
}

#[test]
fn fixed_ratios_are_centered_and_maximal() {
    let video = rect(40, 60, 1920, 1080);
    assert_eq!(crop(WINDOW, video, AspectMode::Wide), Ok(video));
    assert_eq!(
        crop(WINDOW, video, AspectMode::Standard),
        Ok(rect(280, 60, 1440, 1080))
    );
    assert_eq!(
        crop(WINDOW, rect(0, 0, 1000, 1000), AspectMode::Wide),
        Ok(rect(0, 218, 1000, 563))
    );
}

#[test]
fn free_is_relative_to_video_and_uncropped_is_the_window() {
    let video = rect(100, 100, 800, 600);
    let free = AspectMode::Free(NormRect::new(0.25, 0.5, 0.5, 0.5).unwrap());
    assert_eq!(crop(WINDOW, video, free), Ok(rect(300, 400, 400, 300)));
    let sliver = AspectMode::Free(NormRect::new(0.9999, 0.9999, 0.0001, 0.0001).unwrap());
    assert_eq!(crop(WINDOW, video, sliver), Ok(rect(899, 699, 1, 1)));
    assert_eq!(
        crop(WINDOW, video, AspectMode::Uncropped),
        Ok(rect(0, 0, 2000, 1200))
    );
}

#[test]
fn invalid_crop_input_is_rejected() {
    let cases = [
        (size(0, 10), rect(0, 0, 1, 1), FramingError::EmptySize),
        (size(10, 0), rect(0, 0, 1, 1), FramingError::EmptySize),
        (size(10, 10), rect(0, 0, 0, 1), FramingError::OutsideWindow),
        (size(10, 10), rect(0, 0, 1, 0), FramingError::OutsideWindow),
        (size(10, 10), rect(5, 0, 6, 1), FramingError::OutsideWindow),
        (size(10, 10), rect(0, 5, 1, 6), FramingError::OutsideWindow),
    ];
    for (window, video, error) in cases {
        assert_eq!(crop(window, video, AspectMode::Auto), Err(error));
    }
}

#[test]
fn norm_rect_accepts_only_the_unit_square() {
    assert!(NormRect::new(0.0, 0.0, 1.0, 1.0).is_ok());
    let invalid = [
        (-0.1, 0.0, 0.5, 0.5),
        (0.0, -0.1, 0.5, 0.5),
        (0.0, 0.0, 0.0, 0.5),
        (0.0, 0.0, 0.5, 0.0),
        (0.6, 0.0, 0.5, 0.5),
        (0.0, 0.6, 0.5, 0.5),
        (f64::NAN, 0.0, 0.5, 0.5),
    ];
    for (x, y, width, height) in invalid {
        assert_eq!(
            NormRect::new(x, y, width, height),
            Err(FramingError::OutOfRange)
        );
    }
}

fn element(width: f64, height: f64, ratio: f64) -> VideoElement {
    VideoElement {
        left: 10.0,
        top: 20.0,
        width,
        height,
        device_pixel_ratio: ratio,
        viewport_origin: (8, 80),
        intrinsic: size(1920, 1080),
    }
}

#[test]
fn element_letterbox_is_removed_at_every_scale() {
    let window = size(4000, 3000);
    let cases = [
        (element(640.0, 360.0, 1.0), rect(18, 100, 640, 360)),
        (element(640.0, 480.0, 1.0), rect(18, 160, 640, 360)),
        (element(800.0, 360.0, 1.0), rect(98, 100, 640, 360)),
        (element(640.0, 360.0, 1.25), rect(21, 105, 800, 450)),
        (element(640.0, 360.0, 1.5), rect(23, 110, 960, 540)),
        (element(640.0, 360.0, 2.0), rect(28, 120, 1280, 720)),
    ];
    for (input, expected) in cases {
        assert_eq!(video_content_rect(window, input), Ok(expected));
    }
}

#[test]
fn element_is_clipped_to_the_window() {
    let clipped = video_content_rect(size(400, 300), element(640.0, 360.0, 1.0));
    assert_eq!(clipped, Ok(rect(18, 100, 382, 200)));
    let gone = video_content_rect(size(10, 10), element(640.0, 360.0, 1.0));
    assert_eq!(gone, Err(FramingError::OutsideWindow));
}

#[test]
fn element_without_area_is_rejected() {
    let window = size(100, 100);
    let mut no_video = element(10.0, 10.0, 1.0);
    no_video.intrinsic = size(0, 1080);
    let mut no_video_height = element(10.0, 10.0, 1.0);
    no_video_height.intrinsic = size(1920, 0);
    for input in [
        element(0.0, 10.0, 1.0),
        element(10.0, -1.0, 1.0),
        element(10.0, 10.0, f64::NAN),
        no_video,
        no_video_height,
    ] {
        assert_eq!(
            video_content_rect(window, input),
            Err(FramingError::EmptySize)
        );
    }
}

fn boxed(window: Size, content: PixelRect, inside: u8, outside: u8) -> Vec<u8> {
    (0..window.height)
        .flat_map(|y| (0..window.width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let within = x >= content.x
                && x < content.x + content.width
                && y >= content.y
                && y < content.y + content.height;
            if within { inside } else { outside }
        })
        .collect()
}

#[test]
fn black_bars_are_detected_exactly() {
    let window = size(64, 48);
    for content in [
        rect(0, 6, 64, 36),
        rect(8, 0, 48, 48),
        rect(3, 5, 7, 11),
        rect(63, 47, 1, 1),
        rect(0, 0, 64, 48),
    ] {
        let luma = boxed(window, content, 21, 20);
        assert_eq!(detect_content(&luma, window), Ok(Some(content)));
    }
}

#[test]
fn dark_frame_has_no_content() {
    let window = size(8, 8);
    assert_eq!(detect_content(&[20; 64], window), Ok(None));
}

#[test]
fn malformed_luma_is_rejected() {
    assert_eq!(
        detect_content(&[0; 3], size(2, 2)),
        Err(FramingError::BufferMismatch)
    );
    assert_eq!(
        detect_content(&[], size(0, 2)),
        Err(FramingError::EmptySize)
    );
    assert_eq!(
        detect_content(&[], size(2, 0)),
        Err(FramingError::EmptySize)
    );
}

#[test]
fn viewport_origin_sits_below_the_browser_chrome_and_is_centered() {
    let client = PixelRect {
        x: 8,
        y: 0,
        width: 1288,
        height: 900,
    };
    assert_eq!(
        viewport_origin(client, (1024.0, 600.0), 1.25),
        Ok((12, 150))
    );
}

#[test]
fn viewport_origin_absorbs_one_css_pixel_of_rounding_only() {
    let client = PixelRect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    assert_eq!(viewport_origin(client, (67.0, 67.0), 1.5), Ok((0, 0)));
    assert_eq!(
        viewport_origin(client, (68.0, 50.0), 1.5),
        Err(FramingError::OutsideWindow)
    );
    assert_eq!(
        viewport_origin(client, (50.0, 68.0), 1.5),
        Err(FramingError::OutsideWindow)
    );
}

#[test]
fn viewport_origin_rejects_unusable_metrics() {
    let client = PixelRect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    for (inner, ratio) in [((0.0, 1.0), 1.0), ((1.0, f64::NAN), 1.0), ((1.0, 1.0), 0.0)] {
        assert_eq!(
            viewport_origin(client, inner, ratio),
            Err(FramingError::EmptySize)
        );
    }
}
