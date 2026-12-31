use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use animemoria_gif::{GifError, GifQuality, GifRequest, Looping, export};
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
    colors: usize,
}

fn read(path: &Path) -> Shown {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(File::open(path).unwrap()).unwrap();
    let mut delays = Vec::new();
    let mut colors = HashSet::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        delays.push(frame.delay);
        let pixels = frame.buffer.as_chunks::<4>().0;
        colors.extend(pixels.iter().filter(|pixel| pixel[3] != 0).copied());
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
        colors: colors.len(),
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
            width: Some(320),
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
fn trims_crops_and_loops() {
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
}

#[test]
fn keeps_the_cut_size_unless_a_narrower_width_is_asked_for() {
    let directory = tempfile::tempdir().unwrap();
    let input = video_of(directory.path(), "800x450", "24", 1);
    let output = directory.path().join("out.gif");
    let half = CropRatio {
        x: 0.25,
        y: 0.0,
        width: 0.5,
        height: 1.0,
    };
    for (crop, width, expected) in [
        (None, None, (800, 450)),
        (Some(half), None, (400, 450)),
        (None, Some(640), (640, 360)),
        (Some(half), Some(640), (400, 450)),
    ] {
        let request = GifRequest {
            crop,
            width,
            ..GifRequest::new("ffmpeg".into(), input.clone())
        };
        let report = export(&request, &output).unwrap();
        assert_eq!((report.width, report.height), expected, "{width:?}");
        let shown = read(&output);
        assert_eq!((u32::from(shown.width), u32::from(shown.height)), expected);
    }
}

#[test]
fn each_quality_caps_the_frame_rate_and_the_colors() {
    let directory = tempfile::tempdir().unwrap();
    let input = video(directory.path(), "30", 2);
    let output = directory.path().join("out.gif");
    let sizes: Vec<u64> = [
        (GifQuality::Low, 20, 64),
        (GifQuality::Medium, 30, 128),
        (GifQuality::High, 48, 256),
        (GifQuality::Best, 60, 256),
    ]
    .into_iter()
    .map(|(quality, frames, colors)| {
        let request = GifRequest {
            quality,
            ..GifRequest::new("ffmpeg".into(), input.clone())
        };
        let report = export(&request, &output).unwrap();
        let shown = read(&output);
        assert_eq!(shown.delays.len(), frames, "{quality:?}");
        assert!(shown.colors <= colors, "{quality:?} {}", shown.colors);
        assert!((length(&shown) - 2.0).abs() <= 0.01, "{quality:?}");
        report.bytes
    })
    .collect();
    assert!(sizes[0] < sizes[3], "{sizes:?}");
    assert_eq!(GifQuality::default(), GifQuality::High);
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
