use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use animemoria_core::{PixelRect, Size};
use animemoria_gif::{GifQuality, Looping};
use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_media::{PixelLayout, RawFrame, probe, write_candidates};
use animemoria_ui::{
    Crop, CropDrag, Document, EditError, Fit, GifChoice, GifSize, Grip, Hold, Kind, Shape, Still,
    Timeline, Video, open, output_path,
};

const BOUNDS: Size = Size {
    width: 1920,
    height: 1080,
};

fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn tools() -> Tools {
    Tools {
        ffmpeg: "ffmpeg".into(),
        encoder: "libx264".into(),
        bitrate_mbps: 12,
    }
}

#[test]
fn the_free_frame_moves_and_resizes_inside_the_picture() {
    let crop = Crop::new(BOUNDS, rect(100, 100, 400, 300));
    assert_eq!(
        crop.grip((101.0, 99.0), 8.0),
        Grip::Corner {
            right: false,
            bottom: false
        }
    );
    assert_eq!(
        crop.grip((500.0, 400.0), 8.0),
        Grip::Corner {
            right: true,
            bottom: true
        }
    );
    assert_eq!(crop.grip((300.0, 250.0), 8.0), Grip::Move);
    assert_eq!(
        crop.dragged(Grip::Move, (-500.0, 5000.0)).rect(),
        rect(0, 780, 400, 300)
    );
    let grown = crop.dragged(
        Grip::Corner {
            right: true,
            bottom: true,
        },
        (100.0, -100.0),
    );
    assert_eq!(grown.rect(), rect(100, 100, 500, 200));
    let pulled = crop.dragged(
        Grip::Corner {
            right: false,
            bottom: false,
        },
        (-500.0, 50.0),
    );
    assert_eq!(pulled.rect(), rect(0, 150, 500, 250));
    let crushed = crop.dragged(
        Grip::Corner {
            right: true,
            bottom: true,
        },
        (-900.0, -900.0),
    );
    assert_eq!(crushed.rect(), rect(100, 100, 16, 16));
}

#[test]
fn a_fixed_ratio_is_kept_until_released() {
    let mut crop = Crop::full(BOUNDS);
    crop.shape(Shape::Standard);
    assert_eq!(crop.rect(), rect(240, 0, 1440, 1080));
    assert!(crop.locked() && !crop.whole());
    let smaller = crop.dragged(
        Grip::Corner {
            right: true,
            bottom: true,
        },
        (-400.0, 0.0),
    );
    assert_eq!(smaller.rect(), rect(240, 0, 1040, 780));
    crop.shape(Shape::Free);
    assert!(!crop.locked());
    crop.lock(true);
    assert!(crop.locked());
    crop.shape(Shape::Wide);
    assert_eq!(crop.rect(), rect(0, 0, 1920, 1080));
    crop.shape(Shape::Full);
    assert!(crop.whole());
    let ratios = Crop::new(BOUNDS, rect(960, 540, 960, 540)).ratios();
    assert_eq!(
        (ratios.x, ratios.y, ratios.width, ratios.height),
        (0.5, 0.5, 0.5, 0.5)
    );
    let mut tall = Crop::full(Size {
        width: 400,
        height: 900,
    });
    tall.shape(Shape::Wide);
    assert_eq!(tall.rect(), rect(0, 337, 400, 225));
}

#[test]
fn pointer_positions_map_into_the_shown_picture() {
    let fit = Fit::new(BOUNDS, (960.0, 960.0), 0.0);
    assert_eq!((fit.scale, fit.left, fit.top), (0.5, 0.0, 210.0));
    assert_eq!(fit.source((480.0, 480.0)), (960.0, 540.0));
    let framed = Fit::new(BOUNDS, (992.0, 992.0), 16.0);
    assert_eq!((framed.scale, framed.left, framed.top), (0.5, 16.0, 226.0));
    assert_eq!(framed.source((496.0, 496.0)), (960.0, 540.0));
}

fn candidates(directory: &Path) {
    let frames: Vec<RawFrame> = [(40, 60u8), (80, 120), (120, 180)]
        .map(|(at, luma)| {
            let mut pixels = vec![luma; 64 * 36];
            pixels.resize(64 * 36 * 3 / 2, 128);
            RawFrame {
                at: Duration::from_millis(at),
                width: 64,
                height: 36,
                layout: PixelLayout::Nv12,
                pixels: pixels.into(),
            }
        })
        .to_vec();
    write_candidates(
        directory,
        &frames,
        Duration::from_millis(80),
        rect(0, 0, 64, 36),
    )
    .unwrap();
}

#[test]
fn a_screenshot_can_be_swapped_for_a_neighbouring_frame_and_saved_again() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().join("cache");
    candidates(&cache);
    let tools = tools();
    let mut still = Still::open(&tools, Path::new("shot.png"), Some(&cache)).unwrap();
    assert_eq!((still.count(), still.index()), (3, 1));
    let selected = still.picture().unwrap();
    still.step(-5);
    assert_eq!(still.index(), 0);
    assert!((still.offset_seconds() + 0.04).abs() < 1e-9);
    assert!(still.picture().unwrap().rgb[0] < selected.rgb[0]);
    still.step(5);
    assert_eq!(still.index(), 2);
    still.crop = Crop::new(
        Size {
            width: 64,
            height: 36,
        },
        rect(8, 4, 20, 10),
    );
    let saved = output_path(&directory.path().join("shot.png"), "png");
    assert_eq!(saved, directory.path().join("shot-edit.png"));
    let picture = still.save(&saved).unwrap();
    assert_eq!(
        (picture.width, picture.height, picture.rgb.len()),
        (20, 10, 600)
    );
    let next = output_path(&directory.path().join("shot.png"), "png");
    assert_eq!(next.file_name().unwrap(), "shot-edit-2.png");

    let reopened = Still::open(&tools, &saved, Some(&directory.path().join("gone"))).unwrap();
    assert_eq!((reopened.count(), reopened.offset_seconds()), (1, 0.0));
    assert_eq!(reopened.picture().unwrap().rgb, picture.rgb);
}

fn video() -> &'static Path {
    static SOURCE: OnceLock<PathBuf> = OnceLock::new();
    SOURCE.get_or_init(generate)
}

fn generate() -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("editor");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("source.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=24:duration=4",
        ])
        .args(["-f", "lavfi", "-i", "sine=duration=4"])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    path
}

#[test]
fn a_video_is_trimmed_and_cropped_into_mp4_and_gif() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools();
    let source = directory.path().join("source.mp4");
    std::fs::copy(video(), &source).unwrap();
    let mut edit = Video::open(&tools, &source).unwrap();
    assert_eq!(edit.duration(), Duration::from_secs(4));
    edit.end_at(Duration::from_secs(3));
    edit.start_at(Duration::from_secs(1));
    assert_eq!(
        edit.range(),
        (Duration::from_secs(1), Duration::from_secs(3))
    );
    assert_eq!(edit.gif_length(), Duration::from_secs(2));
    edit.crop.shape(Shape::Standard);
    let preview = edit.preview(&tools, Duration::from_secs(9)).unwrap();
    assert_eq!((preview.width, preview.height), (640, 360));

    let mp4 = output_path(edit.path(), "mp4");
    assert_eq!(mp4.parent(), edit.path().parent());
    edit.save_video(&tools, &mp4).unwrap();
    let info = probe(&tools.ffmpeg, &mp4).unwrap();
    assert_eq!((info.width, info.height), (480, 360));
    assert!(
        (info.duration.as_secs_f64() - 2.0).abs() < 0.1,
        "{:?}",
        info.duration
    );

    let gif = output_path(edit.path(), "gif");
    let choice = GifChoice {
        looping: Looping::Once,
        size: GifSize::Small,
        quality: GifQuality::Low,
    };
    let report = edit.save_gif(&tools, choice, &gif).unwrap();
    assert_eq!((report.width, report.height), (320, 240));

    edit.drag(Hold::Position, Duration::from_secs(9));
    assert_eq!(edit.position(), Duration::from_secs(4));
    edit.drag(Hold::Start, Duration::from_secs(2));
    assert_eq!(
        (edit.position(), edit.range().0),
        (Duration::from_secs(2), Duration::from_secs(2))
    );
    edit.drag(Hold::End, Duration::from_secs(1));
    assert_eq!(edit.position(), Duration::from_secs(1));
    assert_eq!(
        edit.range(),
        (Duration::from_millis(900), Duration::from_secs(1))
    );
    edit.start_at(Duration::from_secs(10));
    assert_eq!(edit.range().1, Duration::from_secs(4));
    edit.end_at(Duration::ZERO);
    assert_eq!(edit.range(), (Duration::ZERO, Duration::from_millis(100)));
}

#[test]
fn a_document_is_chosen_by_the_kind_of_file() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools();
    let cache = directory.path().join("cache");
    candidates(&cache);
    let capture = CaptureSummary {
        id: 1,
        kind: "screenshot".into(),
        path: "shot.PNG".into(),
        created_unix_ms: 0,
        candidates: Some(cache),
    };
    let opened = open(&tools, &capture.path, Some(&capture)).unwrap();
    assert!(matches!(opened, Document::Still(still) if still.count() == 3));
    let moving = open(&tools, video(), None).unwrap();
    assert!(matches!(moving, Document::Video(_)));
    assert!(matches!(
        Kind::of(Path::new("notes.txt")),
        Err(EditError::Unsupported)
    ));
    assert!(open(&tools, Path::new("missing.mp4"), None).is_err());
}

#[test]
fn an_edit_is_named_beside_its_source() {
    let source = Path::new("work").join("episode").join("120000-000.png");
    assert_eq!(
        output_path(&source, "gif"),
        Path::new("work")
            .join("episode")
            .join("120000-000-edit.gif")
    );
    assert_eq!(
        output_path(Path::new("clip.mp4"), "mp4"),
        Path::new("clip-edit.mp4")
    );
}

#[test]
fn a_crop_is_dragged_in_the_pixels_of_the_shown_area() {
    let crop = Crop::new(BOUNDS, rect(960, 540, 480, 270));
    let area = (992.0, 992.0);
    let moving = CropDrag::begin(crop, area, (616.0, 566.0), 1.0);
    assert_eq!(moving.to((616.0, 566.0)).rect(), crop.rect());
    assert_eq!(moving.to((566.0, 586.0)).rect(), rect(860, 580, 480, 270));
    let corner = CropDrag::begin(crop, area, (742.0, 638.0), 1.0);
    assert_eq!(corner.to((792.0, 663.0)).rect(), rect(960, 540, 580, 320));
}

fn timeline(start: u64, end: u64) -> Timeline {
    Timeline {
        duration: Duration::from_secs(10),
        range: (Duration::from_secs(start), Duration::from_secs(end)),
    }
}

#[test]
fn a_press_on_the_bar_takes_the_nearest_handle_or_the_position() {
    let line = timeline(2, 8);
    for (x, hold) in [
        (200.0, Hold::Start),
        (210.0, Hold::Start),
        (211.0, Hold::Position),
        (500.0, Hold::Position),
        (791.0, Hold::End),
        (800.0, Hold::End),
    ] {
        assert_eq!(line.hold(x, 1000.0), hold, "{x}");
    }
    let narrow = timeline(5, 5);
    assert_eq!(narrow.hold(499.0, 1000.0), Hold::Start);
    assert_eq!(narrow.hold(501.0, 1000.0), Hold::End);
}

#[test]
fn places_on_the_bar_stand_for_times_within_the_video() {
    let line = timeline(0, 10);
    assert_eq!(line.time(-5.0, 1000.0), Duration::ZERO);
    assert_eq!(line.time(250.0, 1000.0), Duration::from_millis(2500));
    assert_eq!(line.time(2000.0, 1000.0), Duration::from_secs(10));
    assert_eq!(line.time(10.0, 0.0), Duration::ZERO);
    assert_eq!(line.fraction(Duration::from_secs(5)), 0.5);
    assert_eq!(line.fraction(Duration::from_secs(20)), 1.0);
    let empty = Timeline {
        duration: Duration::ZERO,
        ..line
    };
    assert_eq!(empty.fraction(Duration::from_secs(1)), 0.0);
}

#[test]
fn a_new_gif_choice_is_looping_large_and_high() {
    let choice = GifChoice::default();
    assert_eq!(
        (choice.looping, choice.size, choice.quality),
        (Looping::Forever, GifSize::Large, GifQuality::High)
    );
    let widths = [
        GifSize::Small,
        GifSize::Medium,
        GifSize::Large,
        GifSize::Original,
    ]
    .map(GifSize::width);
    assert_eq!(widths, [Some(320), Some(480), Some(640), None]);
}

fn wide_video() -> &'static Path {
    static SOURCE: OnceLock<PathBuf> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("still-frame");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("wide.mp4");
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=10:duration=2",
            "-pix_fmt",
            "yuv420p",
            path.to_str().unwrap(),
        ]);
        path
    })
}

fn ffmpeg(arguments: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(arguments)
        .status()
        .unwrap();
    assert!(status.success());
}

fn pixels(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    (info.width, info.height, pixels)
}

fn apart(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    total as f64 / a.len() as f64
}

#[test]
fn the_shown_frame_is_saved_at_full_resolution_and_cropped() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools();
    let mut video = Video::open(&tools, wide_video()).unwrap();
    video.drag(Hold::Position, Duration::from_secs(1));
    let whole = video
        .save_frame(&tools, &directory.path().join("whole.png"))
        .unwrap();
    assert_eq!((whole.width, whole.height), (1280, 720));

    video.crop = Crop::new(
        Size {
            width: 1280,
            height: 720,
        },
        rect(100, 60, 640, 360),
    );
    let saved = directory.path().join("nested").join("frame.png");
    let cut = video.save_frame(&tools, &saved).unwrap();
    assert_eq!((cut.width, cut.height), (640, 360));
    assert_eq!(pixels(&saved), (640, 360, cut.rgb.clone()));

    let expected = directory.path().join("expected.png");
    ffmpeg(&[
        "-ss",
        "1",
        "-i",
        wide_video().to_str().unwrap(),
        "-vf",
        "format=rgb24,crop=640:360:100:60",
        "-frames:v",
        "1",
        expected.to_str().unwrap(),
    ]);
    let (.., oracle) = pixels(&expected);
    assert!(
        apart(&cut.rgb, &oracle) < 3.0,
        "{}",
        apart(&cut.rgb, &oracle)
    );
    video.drag(Hold::Position, Duration::ZERO);
    let earlier = video
        .save_frame(&tools, &directory.path().join("earlier.png"))
        .unwrap();
    assert!(apart(&earlier.rgb, &oracle) > 3.0);
}
