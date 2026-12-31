use std::path::{Path, PathBuf};
use std::time::Duration;

use animemoria_capture::WindowGeometry;
use animemoria_core::{AspectSetting, Episode, PixelRect, Playback, WindowState, Work};
use animemoria_ipc::VideoBox;
use animemoria_media::{PixelLayout, RawFrame};
use chrono::{Local, TimeZone};

use crate::paths::{capture_path, ffmpeg_directories, resolve_ffmpeg};
use crate::region::{crop_ratio, region};
use crate::resident::choose_target;
use crate::telemetry::{Sent, pause};

fn window(id: u64, audible: bool, active: bool) -> WindowState {
    WindowState {
        id,
        playback: Playback::Unknown,
        audible,
        active,
    }
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn picture(width: u32, height: u32, lit: PixelRect) -> RawFrame {
    let mut pixels = vec![16; (width * height) as usize];
    for y in lit.y..lit.y + lit.height {
        let row = (y * width + lit.x) as usize;
        pixels[row..row + lit.width as usize].fill(200);
    }
    pixels.resize((width * height * 3 / 2) as usize, 128);
    RawFrame {
        at: Duration::ZERO,
        width,
        height,
        layout: PixelLayout::Nv12,
        pixels: pixels.into(),
    }
}

#[test]
fn keeps_following_the_audible_window_while_another_gains_focus() {
    let windows = [window(1, true, false), window(2, true, true)];
    assert_eq!(choose_target(&windows, None, None, Some(1)), Some(1));
    assert_eq!(choose_target(&windows, None, None, None), Some(2));
}

#[test]
fn moves_on_when_the_followed_window_falls_silent() {
    let windows = [window(1, false, false), window(2, true, false)];
    assert_eq!(choose_target(&windows, None, None, Some(1)), Some(2));
    let silent = [window(1, true, false), window(2, true, false)];
    assert_eq!(choose_target(&silent, None, None, None), Some(1));
    assert_eq!(choose_target(&[], Some(1), Some(1), Some(1)), None);
}

#[test]
fn cuts_away_black_bars_inside_the_page() {
    let frame = picture(320, 200, rect(40, 20, 240, 180));
    let geometry = WindowGeometry {
        client: rect(0, 20, 320, 180),
        viewport: None,
    };
    let found = region(&frame, Some(geometry), None, AspectSetting::Auto);
    assert_eq!(found, rect(40, 20, 240, 180));
    let uncut = region(&frame, Some(geometry), None, AspectSetting::Uncropped);
    assert_eq!(uncut, rect(0, 0, 320, 200));
}

#[test]
fn keeps_the_shown_area_when_the_picture_is_mostly_dark() {
    let frame = picture(320, 180, rect(0, 0, 20, 20));
    assert_eq!(
        region(&frame, None, None, AspectSetting::Auto),
        rect(0, 0, 320, 180)
    );
    assert_eq!(
        region(&frame, None, None, AspectSetting::Standard),
        rect(40, 0, 240, 180)
    );
}

#[test]
fn a_window_area_outside_the_picture_is_ignored() {
    let frame = picture(320, 180, rect(0, 0, 320, 180));
    let geometry = WindowGeometry {
        client: rect(0, 0, 320, 180),
        viewport: Some(rect(400, 0, 10, 10)),
    };
    let found = region(&frame, Some(geometry), None, AspectSetting::Wide);
    assert_eq!(found, rect(0, 0, 320, 180));
}

#[test]
fn only_a_real_cut_asks_for_cropping() {
    assert_eq!(crop_ratio(rect(0, 0, 320, 180), 321, 181), None);
    let ratio = crop_ratio(rect(80, 0, 160, 180), 320, 180).unwrap();
    assert_eq!((ratio.x, ratio.width, ratio.height), (0.25, 0.5, 1.0));
}

#[test]
fn prefers_the_bundled_encoder_then_the_configured_one() {
    let directory = Path::new("app");
    let configured = Some(PathBuf::from("elsewhere/ffmpeg"));
    let searched = [PathBuf::from("first")];
    let bundled = resolve_ffmpeg(directory, "ffmpeg", configured.clone(), &searched, |_| true);
    assert_eq!(bundled, directory.join("ffmpeg"));
    let chosen = resolve_ffmpeg(directory, "ffmpeg", configured, &searched, |candidate| {
        !candidate.starts_with(directory)
    });
    assert_eq!(chosen, PathBuf::from("elsewhere/ffmpeg"));
}

#[test]
fn searches_the_directories_in_order_before_giving_up() {
    let directory = Path::new("app");
    let searched = [PathBuf::from("first"), PathBuf::from("second")];
    let search = |present: &[&str]| {
        let present: Vec<PathBuf> = present
            .iter()
            .map(|name| Path::new(name).join("ffmpeg"))
            .collect();
        resolve_ffmpeg(directory, "ffmpeg", None, &searched, |candidate| {
            present.iter().any(|path| path == candidate)
        })
    };
    assert_eq!(search(&["first", "second"]), searched[0].join("ffmpeg"));
    assert_eq!(search(&["second"]), searched[1].join("ffmpeg"));
    assert_eq!(search(&[]), PathBuf::from("ffmpeg"));
}

#[test]
fn looks_in_the_homebrew_directories_after_the_path() {
    let homebrew = [
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    let path = std::env::join_paths(["first", "second"]).unwrap();
    let expected = [PathBuf::from("first"), PathBuf::from("second")];
    assert_eq!(
        ffmpeg_directories(Some(&path)),
        [expected, homebrew.clone()].concat()
    );
    assert_eq!(ffmpeg_directories(None), homebrew);
}

#[test]
fn names_captures_by_date_without_overwriting() {
    let time = Local.with_ymd_and_hms(2026, 3, 5, 21, 4, 9).unwrap();
    let directory = Path::new("root").join("2026-03-05");
    let first = capture_path(Path::new("root"), None, time, "png", |_| false);
    assert_eq!(first, directory.join("210409-000.png"));
    let next = capture_path(Path::new("root"), None, time, "png", |p| p == first);
    assert_eq!(next, directory.join("210409-000-2.png"));
}

#[test]
fn the_reported_video_is_placed_by_the_drawing_area_or_the_window_bottom() {
    let frame = picture(320, 200, rect(0, 0, 320, 200));
    let element = VideoBox {
        left: 0.0,
        top: 0.0,
        width: 320.0,
        height: 180.0,
        inner_width: 320.0,
        inner_height: 180.0,
        device_pixel_ratio: 1.0,
        video_width: 16,
        video_height: 9,
    };
    let inside = |viewport| WindowGeometry {
        client: rect(0, 0, 320, 200),
        viewport,
    };
    let found = |geometry, element: &VideoBox| {
        region(&frame, Some(geometry), Some(element), AspectSetting::Auto)
    };
    let drawn = found(inside(Some(rect(0, 12, 320, 180))), &element);
    assert_eq!(drawn, rect(0, 12, 320, 180));
    assert_eq!(found(inside(None), &element), rect(0, 20, 320, 180));
    let unloaded = VideoBox {
        video_width: 0,
        ..element
    };
    assert_eq!(found(inside(None), &unloaded), rect(0, 0, 320, 200));
}

#[test]
fn files_captures_under_the_work_and_episode() {
    let time = Local.with_ymd_and_hms(2026, 3, 5, 21, 4, 9).unwrap();
    let mut work = Work {
        title: "A/B".into(),
        episode: Some(Episode::Number(2)),
        confidence: 0.9,
    };
    let path = |work: &Work| capture_path(Path::new("root"), Some(work), time, "png", |_| false);
    let folder = Path::new("root").join("A_B");
    assert_eq!(path(&work), folder.join("第2話").join("210409-000.png"));
    work.episode = None;
    assert_eq!(path(&work), folder.join("210409-000.png"));
    work.title = "..".into();
    assert_eq!(
        path(&work),
        Path::new("root").join("2026-03-05").join("210409-000.png")
    );
}

#[test]
fn ranks_recording_then_playback_then_sound_then_the_held_then_the_front_window() {
    let mut windows = vec![
        window(1, false, true),
        window(2, false, false),
        window(3, true, false),
        WindowState {
            playback: Playback::Playing,
            ..window(4, false, false)
        },
        window(5, false, false),
    ];
    let pick =
        |windows: &[WindowState], recorded| choose_target(windows, recorded, Some(2), Some(3));
    assert_eq!(pick(&windows, Some(5)), Some(5));
    assert_eq!(pick(&windows, Some(9)), Some(4));
    windows.remove(3);
    assert_eq!(pick(&windows, None), Some(3));
    windows.remove(2);
    assert_eq!(pick(&windows, None), Some(2));
    windows.remove(1);
    assert_eq!(pick(&windows, None), Some(1));
    windows[0].active = false;
    assert_eq!(pick(&windows, None), None);
}

#[test]
fn a_window_that_stopped_playing_does_not_outrank_the_front_window() {
    let stopped = WindowState {
        playback: Playback::StoppedAt(Duration::ZERO),
        ..window(1, false, false)
    };
    let front = window(2, false, true);
    assert_eq!(
        choose_target(&[stopped, front], None, None, Some(1)),
        Some(2)
    );
}

#[test]
fn delivery_waits_longer_after_every_failure() {
    let seconds = |failures, sent| pause(failures, sent).as_secs();
    assert_eq!(seconds(0, Some(Sent::Part)), 0);
    assert_eq!(seconds(0, Some(Sent::Everything)), 60);
    assert_eq!(seconds(1, None), 30);
    assert_eq!(seconds(2, None), 60);
    assert_eq!(seconds(7, None), 1920);
    assert_eq!(seconds(8, None), 3600);
    assert_eq!(seconds(u32::MAX, None), 3600);
}
