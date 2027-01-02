use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use animemoria_core::PixelRect;
use animemoria_ipc::Tools;
use animemoria_stitch::Mode;
use animemoria_ui::{EditError, PanSource, PanView, Video, compose_pan, extract, pan_size};

fn tools() -> Tools {
    Tools {
        ffmpeg: "ffmpeg".into(),
        encoder: "libx264".into(),
        bitrate_mbps: 12,
    }
}

fn ffmpeg(arguments: &[&str], output: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(arguments)
        .arg(output)
        .status()
        .unwrap();
    assert!(status.success());
}

fn generate() -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pan");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("pan.mp4");
    let pan = "mandelbrot=size=960x360:rate=24:maxiter=64,trim=end_frame=1,loop=-1:1,\
               crop=320:360:x='min(n*12,640)':y=0,trim=end_frame=48,setpts=N/24/TB";
    let flat = "color=c=orange:size=320x360:rate=24:duration=1";
    let inputs = ["-f", "lavfi", "-i", pan, "-f", "lavfi", "-i", flat];
    let joined = [
        "-filter_complex",
        "[0:v][1:v]concat=n=2:v=1[v]",
        "-map",
        "[v]",
    ];
    let codec = ["-c:v", "libx264", "-preset", "ultrafast"];
    ffmpeg(&[&inputs[..], &joined, &codec].concat(), &path);
    let source = path.to_str().unwrap();
    for extension in ["mkv", "mov"] {
        ffmpeg(
            &["-i", source, "-c", "copy"],
            &path.with_extension(extension),
        );
    }
    path
}

fn open(extension: &str) -> Video {
    static SOURCE: OnceLock<PathBuf> = OnceLock::new();
    let path = SOURCE.get_or_init(generate).with_extension(extension);
    Video::open(&tools(), &path).unwrap()
}

#[test]
fn a_pan_is_extracted_and_composed_from_a_local_video() {
    let [frames, copied] = ["mkv", "mov"].map(|extension| {
        let mut edit = open(extension);
        edit.end_at(Duration::from_secs(2));
        extract(&tools(), &PanSource::new(&edit)).unwrap()
    });
    assert!((29..=31).contains(&frames.len()), "{}", frames.len());
    assert!(copied.len().abs_diff(frames.len()) <= 1, "{}", copied.len());
    let composite = compose_pan(frames).unwrap();
    let (width, height) = composite.size();
    assert!(width.abs_diff(320 + 47 * 12) <= 2, "{width}");
    assert_eq!(height, 360);
}

#[test]
fn a_composite_is_viewed_switched_between_two_modes_and_saved() {
    let directory = tempfile::tempdir().unwrap();
    let mut edit = open("mp4");
    edit.end_at(Duration::from_secs(1));
    let mut composite = compose_pan(extract(&tools(), &PanSource::new(&edit)).unwrap()).unwrap();
    let (width, height) = composite.size();

    let all = composite.crop().rect();
    let view = composite.whole(all, (300, 200));
    let preview = composite.shown(all, view, (300, 200));
    assert!(preview.width <= 300 && preview.height <= 200);
    let close = composite.shown(
        all,
        PanView {
            x: width - 100,
            y: 0,
            step: 1,
        },
        (300, 200),
    );
    assert_eq!((close.width, close.height), (100, 200));

    assert_eq!(composite.mode(), Mode::Seam);
    let seamed = composite.pixels(all);
    composite.use_mode(Mode::Background).unwrap();
    assert_eq!(composite.mode(), Mode::Background);
    assert_eq!(composite.size(), (width, height));
    composite.use_mode(Mode::Seam).unwrap();
    assert_eq!(composite.pixels(all), seamed);

    let path = directory.path().join("edited").join("pan.png");
    let mut last = 0.0;
    composite.save(&path, all, |done| last = done).unwrap();
    assert_eq!(last, 1.0);
    assert!(path.exists());
    assert_eq!(seamed.rgb.len(), width * height * 3);

    let part = PixelRect {
        x: 101,
        y: 20,
        width: 257,
        height: 300,
    };
    let cut = composite.pixels(part);
    assert_eq!((cut.width, cut.height), (257, 300));
    let row = |picture: &[u8], across: usize, x: usize, y: usize| {
        picture[(y * across + x) * 3..][..257 * 3].to_vec()
    };
    for y in [0, 150, 299] {
        assert_eq!(
            row(&cut.rgb, 257, 0, y),
            row(&seamed.rgb, width, 101, 20 + y)
        );
    }
    let cropped = directory.path().join("part.png");
    composite.save(&cropped, part, |_| {}).unwrap();
    let file = std::io::BufReader::new(std::fs::File::open(&cropped).unwrap());
    let reader = png::Decoder::new(file).read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (257, 300));
    let beyond = PixelRect {
        x: width as u32,
        ..part
    };
    assert!(composite.save(&cropped, beyond, |_| {}).is_err());
}

#[test]
fn a_range_with_a_cut_is_saved_without_confirmation() {
    let directory = tempfile::tempdir().unwrap();
    let edit = open("mp4");
    let composite = compose_pan(extract(&tools(), &PanSource::new(&edit)).unwrap()).unwrap();
    let path = directory.path().join("cut.png");
    composite
        .save(&path, composite.crop().rect(), |_| {})
        .unwrap();
    assert!(path.exists());
}

#[test]
fn a_range_without_motion_is_refused_in_one_short_line() {
    let mut edit = open("mp4");
    edit.start_at(Duration::from_millis(2200));
    let frames = extract(&tools(), &PanSource::new(&edit)).unwrap();
    let error = compose_pan(frames).map(|_| ()).unwrap_err();
    assert!(matches!(error, EditError::Motionless));
    assert_eq!(error.to_string(), "動きがありません");
}

#[test]
fn dragging_follows_the_shown_picture_and_stays_inside_the_area() {
    let area = PixelRect {
        x: 0,
        y: 0,
        width: 2000,
        height: 900,
    };
    let from = PanView {
        x: 500,
        y: 100,
        step: 2,
    };
    let moved = from.dragged(area, (-50.0, 10.0), 0.5);
    assert_eq!((moved.x, moved.y, moved.step), (700, 60, 2));
    let clamped = from.dragged(area, (1000.0, -1000.0), 1.0);
    assert_eq!((clamped.x, clamped.y), (0, 899));
}

fn area(width: u32, height: u32) -> PixelRect {
    PixelRect {
        x: 0,
        y: 0,
        width,
        height,
    }
}

#[test]
fn a_pan_is_shrunk_only_as_far_as_its_length_and_size_need() {
    let size = |millis, width, height| {
        pan_size(Duration::from_millis(millis), area(width, height)).unwrap()
    };
    assert_eq!(size(5_000, 2880, 1620), (1920, 1080));
    assert_eq!(size(15_000, 2880, 1620), (1600, 900));
    assert_eq!(size(16_000, 2880, 1620), (1600, 900));
    assert_eq!(size(15_000, 1620, 2880), (900, 1600));
    assert_eq!(size(15_000, 2880, 2880), (1280, 1280));
    assert_eq!(size(15_000, 800, 450), (800, 450));
    assert_eq!(size(1_000, 1921, 1081), (1920, 1080));
    for (millis, side) in [(5_000, 2880), (16_000, 5760)] {
        let (width, height) = size(millis, side, side);
        let frames = (millis as usize * 15).div_ceil(1000);
        assert!(frames * width as usize * height as usize * 3 <= 1_200_000_000);
    }
}

#[test]
fn a_pan_longer_than_fifteen_seconds_and_a_fragment_is_refused() {
    let refused = pan_size(Duration::from_millis(16_001), area(800, 450));
    assert!(matches!(refused, Err(EditError::TooLong)));
}
