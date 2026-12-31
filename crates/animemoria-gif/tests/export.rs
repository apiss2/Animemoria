use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use animemoria_gif::{
    Attempt, Frame, GifError, GifRequest, Looping, dedupe, delays, export, ping_pong,
};
use animemoria_media::CropRatio;

fn video(directory: &Path, rate: &str, seconds: u32) -> PathBuf {
    video_of(directory, "320x180", rate, seconds)
}

fn video_of(directory: &Path, size: &str, rate: &str, seconds: u32) -> PathBuf {
    let path = directory.join("source.mp4");
    let source = format!("testsrc2=size={size}:rate={rate}:duration={seconds}");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", &source])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    path
}

fn source() -> PathBuf {
    static SOURCE: OnceLock<PathBuf> = OnceLock::new();
    SOURCE
        .get_or_init(|| {
            let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gif");
            std::fs::create_dir_all(&directory).unwrap();
            video(&directory, "24", 2)
        })
        .clone()
}

struct Shown {
    width: u16,
    height: u16,
    delays: Vec<u16>,
    repeat: Option<gif::Repeat>,
}

fn read(path: &Path) -> Shown {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(File::open(path).unwrap()).unwrap();
    let mut delays = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        delays.push(frame.delay);
    }
    let bytes = std::fs::read(path).unwrap();
    let repeat = bytes
        .windows(11)
        .any(|window| window == b"NETSCAPE2.0")
        .then(|| decoder.repeat());
    Shown {
        width: decoder.width(),
        height: decoder.height(),
        delays,
        repeat,
    }
}

fn length(shown: &Shown) -> f64 {
    shown.delays.iter().map(|d| f64::from(*d)).sum::<f64>() / 100.0
}

#[test]
fn keeps_the_playing_speed_of_common_frame_rates() {
    for rate in ["24", "24000/1001", "30"] {
        let directory = tempfile::tempdir().unwrap();
        let input = video(directory.path(), rate, 2);
        let output = directory.path().join("out.gif");
        let request = GifRequest {
            width: 320,
            ..GifRequest::new("ffmpeg".into(), input)
        };
        let report = export(&request, &output).unwrap();
        let shown = read(&output);
        assert_eq!((shown.width, shown.height), (320, 180));
        assert_eq!((report.width, report.height), (320, 180));
        assert_eq!(report.bytes, std::fs::metadata(&output).unwrap().len());
        let seconds = if rate == "24000/1001" { 2.002 } else { 2.0 };
        assert!(
            (length(&shown) - seconds).abs() / seconds <= 0.005,
            "{rate} {}",
            length(&shown)
        );
        assert_eq!(shown.repeat, Some(gif::Repeat::Infinite));
    }
}

#[test]
fn trims_crops_loops_and_fits_the_size_limit() {
    let directory = tempfile::tempdir().unwrap();
    let input = source();
    let output = directory.path().join("out.gif");
    let base = GifRequest {
        start: Duration::from_secs(1),
        length: Duration::from_secs(1),
        crop: Some(CropRatio {
            x: 0.25,
            y: 0.0,
            width: 0.5,
            height: 1.0,
        }),
        ..GifRequest::new("ffmpeg".into(), input)
    };
    let once = GifRequest {
        looping: Looping::Once,
        ..base.clone()
    };
    let full = export(&once, &output).unwrap();
    assert_eq!((full.width, full.height), (160, 180));
    let shown = read(&output);
    assert_eq!(shown.repeat, None);
    assert!((length(&shown) - 1.0).abs() <= 0.02);

    let pong = GifRequest {
        looping: Looping::PingPong,
        ..base.clone()
    };
    export(&pong, &output).unwrap();
    let back_and_forth = read(&output);
    assert!(back_and_forth.delays.len() > shown.delays.len());
    assert!(length(&back_and_forth) > 1.8);

    let wide = GifRequest {
        crop: None,
        ..base.clone()
    };
    let full = export(&wide, &output).unwrap();
    assert_eq!((full.width, full.height), (320, 180));
    let limited = GifRequest {
        max_bytes: Some(full.bytes / 3),
        ..wide
    };
    let small = export(&limited, &output).unwrap();
    assert!(small.bytes <= full.bytes / 3);
    assert!(small.width < 320);
    assert!((length(&read(&output)) - 1.0).abs() <= 0.02);

    let impossible = GifRequest {
        max_bytes: Some(10),
        ..base
    };
    assert!(matches!(
        export(&impossible, &output),
        Err(GifError::TooLarge)
    ));
}

#[test]
fn reports_input_that_has_no_picture() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("out.gif");
    let missing = GifRequest::new("ffmpeg".into(), directory.path().join("missing.mp4"));
    assert!(matches!(
        export(&missing, &output),
        Err(GifError::Decode(_))
    ));
    let input = source();
    let beyond = GifRequest {
        start: Duration::from_secs(30),
        ..GifRequest::new("ffmpeg".into(), input)
    };
    assert!(matches!(export(&beyond, &output), Err(GifError::Empty)));
    assert!(!output.exists());
}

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

#[test]
fn a_crop_is_narrowed_until_it_fits_the_size_limit() {
    let directory = tempfile::tempdir().unwrap();
    let input = video_of(directory.path(), "640x360", "24", 2);
    let output = directory.path().join("out.gif");
    let cropped = GifRequest {
        crop: Some(CropRatio {
            x: 0.125,
            y: 0.0,
            width: 0.75,
            height: 1.0,
        }),
        ..GifRequest::new("ffmpeg".into(), input)
    };
    let full = export(&cropped, &output).unwrap();
    assert_eq!((full.width, full.height), (480, 360));
    let limited = GifRequest {
        max_bytes: Some(full.bytes / 3),
        ..cropped
    };
    let small = export(&limited, &output).unwrap();
    assert!(small.bytes <= full.bytes / 3);
    assert!(small.width < 480 && small.width >= 240, "{}", small.width);
    let ratio = f64::from(small.width) / f64::from(small.height);
    assert!((ratio - 4.0 / 3.0).abs() < 0.02, "{ratio}");
    assert_eq!(read(&output).width, small.width as u16);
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
