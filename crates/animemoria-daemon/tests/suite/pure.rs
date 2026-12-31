use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use animemoria_capture::WindowGeometry;
use animemoria_core::{Action, AspectSetting, Episode, PixelRect, Playback, WindowState, Work};
use animemoria_daemon::{
    Browser, InvalidArguments, Layout, TrayItem, capture_path, choose_target, crop_ratio,
    home_argument, region, resolve_ffmpeg, shortcut_conflict, timeline_position,
};
use animemoria_ipc::VideoBox;
use animemoria_media::{PixelLayout, RawFrame};
use chrono::{Local, TimeZone};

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
fn keeps_following_the_playing_window_while_another_gains_focus() {
    let now = Duration::ZERO;
    let windows = [window(1, true, false), window(2, true, true)];
    assert_eq!(choose_target(&windows, None, Some(1), now), Some(1));
    assert_eq!(choose_target(&windows, None, None, now), Some(2));
    assert_eq!(choose_target(&windows, Some(2), Some(1), now), Some(2));
    assert_eq!(choose_target(&windows, Some(9), Some(1), now), Some(1));
}

#[test]
fn moves_on_when_the_followed_window_falls_silent() {
    let now = Duration::ZERO;
    let windows = [window(1, false, false), window(2, true, false)];
    assert_eq!(choose_target(&windows, None, Some(1), now), Some(2));
    let silent = [window(1, true, false), window(2, true, false)];
    assert_eq!(choose_target(&silent, None, None, now), Some(1));
    assert_eq!(choose_target(&[], None, Some(1), now), None);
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
    let bundled = resolve_ffmpeg(directory, "ffmpeg", configured.clone(), |_| true);
    assert_eq!(bundled, directory.join("ffmpeg"));
    let chosen = resolve_ffmpeg(directory, "ffmpeg", configured, |_| false);
    assert_eq!(chosen, PathBuf::from("elsewhere/ffmpeg"));
    let searched = resolve_ffmpeg(directory, "ffmpeg", None, |_| false);
    assert_eq!(searched, PathBuf::from("ffmpeg"));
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
fn creates_every_folder_it_writes_into() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    let layout = Layout::new(&at("config"), &at("data"), &at("pictures"));
    layout.create().unwrap();
    layout.create().unwrap();
    assert!(layout.settings.parent().unwrap().is_dir());
    assert!(layout.cache.is_dir() && layout.logs.is_dir());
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
fn every_browser_is_given_a_manifest_that_admits_the_extension() {
    for browser in Browser::ALL {
        let manifest: serde_json::Value =
            serde_json::from_str(&browser.manifest(Path::new("host.exe"))).unwrap();
        assert_eq!(manifest["name"], "dev.animemoria.host");
        assert_eq!(manifest["path"], "host.exe");
        let key = if browser == Browser::Firefox {
            "allowed_extensions"
        } else {
            "allowed_origins"
        };
        assert_eq!(manifest[key].as_array().unwrap().len(), 1);
        assert!(browser.registry_key().ends_with("dev.animemoria.host"));
    }
}

#[test]
fn reported_playback_takes_over_from_a_window_that_is_only_audible() {
    let now = Duration::from_secs(10);
    let music = window(1, true, true);
    let mut player = window(2, false, false);
    assert_eq!(choose_target(&[music, player], None, Some(1), now), Some(1));
    player.playback = Playback::Playing;
    assert_eq!(choose_target(&[music, player], None, Some(1), now), Some(2));
    assert_eq!(
        choose_target(&[music, player], Some(1), Some(1), now),
        Some(1)
    );
}

#[test]
fn tray_items_survive_their_menu_ids() {
    let commands = TrayItem::COMMANDS.map(|(item, _)| item);
    for item in commands.into_iter().chain([TrayItem::Recent(42)]) {
        assert_eq!(TrayItem::parse(&item.id()), Some(item));
    }
    for unknown in ["", "recent:", "recent:x", "open"] {
        assert_eq!(TrayItem::parse(unknown), None);
    }
}

#[test]
fn reads_the_home_directory_from_the_arguments() {
    let parse = |words: &[&str]| home_argument(words.iter().map(OsString::from));
    assert_eq!(parse(&[]), Ok(None));
    assert_eq!(parse(&["--home", "dir"]), Ok(Some(PathBuf::from("dir"))));
    assert_eq!(
        parse(&["--home", "dir", "more"]),
        Ok(Some(PathBuf::from("dir")))
    );
    for words in [&["--home"][..], &["dir"], &["--other", "dir"], &[""]] {
        assert_eq!(parse(words), Err(InvalidArguments), "{words:?}");
    }
}

#[test]
fn turns_timeline_ticks_into_a_position() {
    assert_eq!(timeline_position(-1), None);
    assert_eq!(timeline_position(0), Some(Duration::ZERO));
    assert_eq!(
        timeline_position(12_345_678),
        Some(Duration::from_nanos(1_234_567_800))
    );
    assert_eq!(
        timeline_position(i64::MAX),
        Some(Duration::from_nanos(u64::MAX))
    );
}

#[test]
fn names_the_shortcuts_another_program_holds() {
    let wanted = BTreeMap::from([
        (Action::Screenshot, "Ctrl+Shift+S".to_owned()),
        (Action::SaveReplay, "Ctrl+Shift+R".to_owned()),
    ]);
    let both = [Action::Screenshot, Action::SaveReplay];
    assert_eq!(
        shortcut_conflict(&wanted, &both),
        "他のアプリが使用中です: Ctrl+Shift+S, Ctrl+Shift+R"
    );
    assert_eq!(
        shortcut_conflict(&wanted, &[Action::SaveReplay]),
        "他のアプリが使用中です: Ctrl+Shift+R"
    );
}
