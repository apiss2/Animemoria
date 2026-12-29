use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use animemoria_ipc::Tools;
use animemoria_stitch::{Area, Mode};
use animemoria_ui::{EditError, PanSource, PanView, Video, candidates, compose_pan, extract};

fn tools(save_root: &Path) -> Tools {
    Tools {
        ffmpeg: "ffmpeg".into(),
        encoder: "libx264".into(),
        save_root: save_root.to_owned(),
        bitrate_mbps: 12,
    }
}

fn video(directory: &Path, extension: &str, codec: &[&str]) -> PathBuf {
    let path = directory.join(format!("pan.{extension}"));
    let pan = "mandelbrot=size=1200x360:rate=24:maxiter=64,trim=end_frame=1,loop=-1:1,\
               crop=480:360:x='min(n*12,720)':y=0,trim=end_frame=48,setpts=N/24/TB";
    let flat = "color=c=orange:size=480x360:rate=24:duration=1";
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", pan])
        .args(["-f", "lavfi", "-i", flat])
        .args([
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1[v]",
            "-map",
            "[v]",
        ])
        .args(codec)
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    path
}

#[test]
fn a_pan_is_found_extracted_composed_and_saved_from_a_local_video() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools(directory.path());
    let codec = ["-c:v", "libx264", "-preset", "ultrafast"];
    for extension in ["mkv", "mov"] {
        let mut edit = Video::open(&tools, &video(directory.path(), extension, &codec)).unwrap();
        let found = candidates(&tools, &edit).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].start < Duration::from_millis(200));
        assert!(found[0].end.abs_diff(Duration::from_secs(2)) < Duration::from_millis(300));
        edit.start_at(found[0].start);
        edit.end_at(Duration::from_secs(2));
        let frames = extract(&tools, &PanSource::new(&edit)).unwrap();
        assert!(frames.len() >= 40, "{}", frames.len());
        let composite = compose_pan(frames, &[]).unwrap();
        assert!(composite.confident(), "{:?}", composite.doubts());
        let (width, height) = composite.size();
        assert!(width.abs_diff(480 + 47 * 12) <= 2, "{width}");
        assert_eq!(height, 360);
    }
}

#[test]
fn a_composite_is_adjusted_by_hand_before_it_is_saved() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools(directory.path());
    let codec = ["-c:v", "libx264", "-preset", "ultrafast"];
    let mut edit = Video::open(&tools, &video(directory.path(), "mp4", &codec)).unwrap();
    edit.end_at(Duration::from_secs(1));
    let frames = extract(&tools, &PanSource::new(&edit)).unwrap();
    let mask = Area {
        x: 0,
        y: 0,
        width: 40,
        height: 40,
    };
    let mut composite = compose_pan(frames, &[mask]).unwrap();
    let count = composite.count();
    let (width, height) = composite.size();
    assert!(composite.doubts().is_empty());
    assert_eq!(composite.outline(0).x, 0);
    assert_eq!(composite.frame(0).width, composite.source_size().width);

    let view = composite.whole((300, 200));
    let preview = composite.shown(view, (300, 200));
    assert!(preview.width <= 300 && preview.height <= 200);
    let close = composite.shown(
        PanView {
            x: width - 100,
            y: 0,
            step: 1,
        },
        (300, 200),
    );
    assert_eq!((close.width, close.height), (100, 200));

    composite.nudge(count - 1, 0.0, 25.0).unwrap();
    assert_eq!(composite.size(), (width, height + 25));
    composite.toggle_excluded(count - 1).unwrap();
    assert!(composite.excluded(count - 1));
    assert!(composite.size().0 < width && composite.size().1 == height);
    composite.toggle_excluded(count - 1).unwrap();
    composite.nudge(count - 1, 0.0, -25.0).unwrap();

    composite.use_mode(Mode::Keep(Vec::new())).unwrap();
    composite.toggle_reference(2).unwrap();
    assert!(composite.reference(2));
    assert!(matches!(composite.mode(), Mode::Keep(chosen) if chosen.len() == 1));
    composite.use_mode(Mode::Seam).unwrap();
    assert!(composite.approved());
    let path = directory.path().join("edited").join("pan.png");
    let mut last = 0.0;
    composite.save(&path, |done| last = done).unwrap();
    assert_eq!(last, 1.0);
    assert!(path.exists());
    assert_eq!(composite.pixels().rgb.len(), width * height * 3);
    for index in 1..count {
        composite.toggle_excluded(index).unwrap();
    }
    assert!(matches!(
        composite.toggle_excluded(0),
        Err(EditError::Stitch(_))
    ));
    assert!(!composite.excluded(0));
}

#[test]
fn a_doubtful_result_is_saved_only_after_confirmation() {
    let directory = tempfile::tempdir().unwrap();
    let tools = tools(directory.path());
    let codec = ["-c:v", "libx264", "-preset", "ultrafast"];
    let edit = Video::open(&tools, &video(directory.path(), "mp4", &codec)).unwrap();
    let frames = extract(&tools, &PanSource::new(&edit)).unwrap();
    let mut composite = compose_pan(frames, &[]).unwrap();
    assert!(!composite.confident() && !composite.approved());
    assert!(!composite.doubts().is_empty());
    let path = directory.path().join("cut.png");
    assert!(matches!(
        composite.save(&path, |_| {}),
        Err(EditError::Unconfirmed)
    ));
    composite.approve();
    composite.save(&path, |_| {}).unwrap();
    assert!(path.exists());
}
