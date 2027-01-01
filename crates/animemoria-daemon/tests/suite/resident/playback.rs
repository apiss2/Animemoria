use super::*;

#[test]
fn a_report_is_never_taken_for_a_window_that_only_shares_the_tab_title() {
    let folder = WindowInfo {
        browser: false,
        ..window(2, "動画再生 - エクスプローラー", false, true)
    };
    let player = window(1, "動画再生 - Google Chrome", false, false);
    let mut rig = Rig::new(vec![folder, player]);
    rig.at(0);
    let report = PlaybackReport {
        window_title: "動画再生".into(),
        playing: true,
        position_seconds: None,
        video: None,
        service: None,
        work_title: None,
        episode: None,
        confidence: None,
    };
    rig.ask(Message::Playback(report));
    rig.at(1100);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
}

#[test]
fn a_report_from_the_browser_starts_recording_a_silent_window() {
    let mut rig = Rig::new(anime(false));
    rig.at(0);
    let report = PlaybackReport {
        window_title: "anime".into(),
        playing: true,
        position_seconds: None,
        video: None,
        service: None,
        work_title: None,
        episode: None,
        confidence: None,
    };
    assert_eq!(
        rig.ask(Message::Playback(report.clone())),
        Message::Accepted
    );
    rig.at(1100);
    assert!(rig.capturing());
    let stopped = PlaybackReport {
        playing: false,
        ..report
    };
    rig.ask(Message::Playback(stopped));
    rig.at(2200);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
}

#[test]
fn a_screenshot_is_cut_to_the_video_and_filed_under_the_work() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1100);
    rig.play([1200, 1300, 1400]);
    rig.press(Action::Screenshot);
    rig.finish();
    let saved = rig.saved();
    let folder = rig.home.path().join("pictures/Animemoria/作品_ 第2期");
    assert_eq!(saved[0].parent(), Some(folder.as_path()));
    let name = saved[0].file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("第03話_00m3"), "{name}");
    let (width, height, _) = grey(&saved[0]);
    assert_eq!((width, height), (320, 160));
}

#[test]
fn reports_of_a_hidden_tab_are_ignored() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    for tab in ["別のタブ", ""] {
        rig.hear(PlaybackReport {
            window_title: tab.into(),
            ..watching(true)
        });
    }
    rig.at(1100);
    assert!(!rig.capturing());
}

#[test]
fn playback_that_is_no_longer_reported_counts_as_stopped() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1100);
    assert!(rig.capturing());
    rig.at(7000);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
}

#[test]
fn a_capture_without_the_extension_is_filed_by_what_the_system_shows() {
    let mut rig = Rig::new(vec![window(1, "作品M 第4話 - Player", false, true)]);
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.fake.world.lock().unwrap().media = vec![MediaSession {
        title: "作品M 第4話".into(),
        artist: String::new(),
        position: Some(ms(9000)),
        playing: true,
    }];
    rig.at(0);
    rig.press(Action::Screenshot);
    rig.finish();
    let folder = rig.home.path().join("pictures/Animemoria/作品M");
    assert_eq!(rig.saved()[0].parent(), Some(folder.as_path()));
}

fn halves(at: Duration) -> CaptureEvent {
    let row: Vec<u8> = (0..WIDTH)
        .map(|x| if x < WIDTH / 2 { 60 } else { 200 })
        .collect();
    let mut pixels = row.repeat(HEIGHT as usize);
    pixels.resize((WIDTH * HEIGHT * 3 / 2) as usize, 128);
    CaptureEvent::Video {
        at,
        format: VideoFormat {
            width: WIDTH,
            height: HEIGHT,
            layout: PixelLayout::Nv12,
        },
        pixels,
    }
}

fn showing(left: f64) -> PlaybackReport {
    let mut report = watching(true);
    if let Some(video) = report.video.as_mut() {
        (video.left, video.top, video.width, video.height) = (left, 45.0, 160.0, 90.0);
        (video.video_width, video.video_height) = (16, 9);
    }
    report
}

fn first_luma(path: &Path) -> u8 {
    let decoded = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    decoded.stdout[0]
}

fn watch_halves(rig: &mut Rig, steps: std::ops::Range<u64>, left: f64) {
    for time in steps.map(|step| step * 100) {
        rig.hear(showing(left));
        let sink = rig.fake.world.lock().unwrap().video.last().cloned();
        sink.unwrap().send(halves(ms(time)));
        rig.at(time);
    }
}

#[test]
fn a_replay_keeps_what_each_moment_showed_when_the_video_moves() {
    let mut rig = Rig::new(browser());
    rig.at(0);
    rig.hear(showing(0.0));
    rig.at(1100);
    watch_halves(&mut rig, 12..35, 0.0);
    watch_halves(&mut rig, 35..60, 160.0);
    rig.press(Action::SaveReplay);
    watch_halves(&mut rig, 60..70, 160.0);
    rig.finish();
    let saved = rig.saved();
    assert!(first_luma(&saved[0]) < 128);
}
