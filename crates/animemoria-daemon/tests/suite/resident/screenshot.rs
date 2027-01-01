use super::*;

#[test]
fn a_screenshot_takes_the_picture_shown_before_the_delay() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play([100, 200, 300, 400, 500, 600]);
    rig.press(Action::Screenshot);
    rig.finish();
    let path = rig.saved().remove(0);
    let picture = (WIDTH, HEIGHT, shade(80));
    assert_eq!(grey(&path), picture);
    assert_eq!(rig.seen().images, [picture]);
    assert_eq!(rig.seen().notices, ["スクリーンショットを保存しました"]);
    assert_eq!(rig.seen().offered, [Some(1)]);
    assert!(path.starts_with(rig.layout.pictures.join("Animemoria")));
    let manifest = rig.layout.cache.join("1").join("candidates.json");
    assert!(!manifest.exists());
    rig.play((7..=16).map(|tick| tick * 100));
    rig.finish();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let frames = manifest["frames"].as_array().unwrap();
    let selected = manifest["selected"].as_u64().unwrap() as usize;
    assert_eq!(frames[selected]["offset_micros"], 0);
    assert!(frames.len() >= 8, "{}", frames.len());
}

#[test]
fn a_screenshot_of_a_silent_window_captures_one_picture_on_demand() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    assert!(!rig.capturing());
    rig.press(Action::Screenshot);
    rig.finish();
    assert!(!rig.capturing());
    assert_eq!(grey(&rig.saved()[0]), (WIDTH, HEIGHT, 128));
    rig.at(2000);
    rig.finish();
    assert!(rig.layout.cache.join("1").join("0.nv12").exists());
}

#[test]
fn immediate_editing_opens_the_screen_for_the_new_capture() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    let settings = Settings {
        edit_mode: animemoria_core::EditMode::Immediately,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
    rig.press(Action::Screenshot);
    rig.finish();
    assert!(rig.seen().opened.is_empty());
    rig.at(2000);
    rig.finish();
    assert_eq!(rig.seen().opened, [Screen::Capture(1)]);
}

#[test]
fn failures_to_take_or_store_a_screenshot_are_reported() {
    let mut rig = Rig::new(Vec::new());
    rig.press(Action::Screenshot);
    assert_eq!(rig.seen().notices, ["撮影できません"]);
    assert_eq!(rig.seen().offered, [None]);

    rig.set_windows(anime(false));
    rig.press(Action::Screenshot);
    assert_eq!(rig.seen().notices.len(), 2);

    rig.fake.world.lock().unwrap().still = Some(126);
    std::fs::create_dir_all(rig.layout.pictures.parent().unwrap()).unwrap();
    std::fs::write(&rig.layout.pictures, b"not a folder").unwrap();
    rig.press(Action::Screenshot);
    rig.finish();
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "スクリーンショットを保存できません"
    );
    assert!(rig.saved().is_empty());
}

#[test]
fn screenshots_taken_in_a_burst_get_their_own_files_and_old_candidates_are_removed() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    for _ in 0..25 {
        rig.press(Action::Screenshot);
    }
    for _ in 0..25 {
        rig.finish();
    }
    let mut saved = rig.saved_all();
    saved.sort();
    saved.dedup();
    assert_eq!(saved.len(), 25);
    assert!(saved.iter().all(|path| path.exists()));
    rig.at(2000);
    for _ in 0..25 {
        rig.finish();
    }
    while let Ok(event) = rig.inbox.recv_timeout(Duration::from_secs(1)) {
        rig.resident.dispatch(event);
    }
    assert_eq!(std::fs::read_dir(&rig.layout.cache).unwrap().count(), 20);
}

#[test]
fn candidates_are_removed_seven_days_after_the_capture() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    rig.press(Action::Screenshot);
    rig.finish();
    rig.at(2000);
    rig.finish();
    let cached = rig.layout.cache.join("1");
    let hour = 60 * 60 * 1000;
    rig.fake.world.lock().unwrap().days = 6;
    rig.at(hour);
    assert!(cached.exists());
    rig.fake.world.lock().unwrap().days = 7;
    rig.at(hour + 1000);
    assert!(cached.exists());
    rig.at(2 * hour);
    rig.finish();
    assert!(!cached.exists());
    assert_eq!(rig.saved().len(), 1);
}

#[test]
fn the_editor_reads_and_adds_captures_through_requests() {
    let mut rig = Rig::new(Vec::new());
    let added = rig.ask(Message::AddCapture {
        kind: "gif".into(),
        path: "made.gif".into(),
        source: None,
    });
    assert_eq!(added, Message::Accepted);
    let Message::Captures { captures } = rig.ask(Message::GetCaptures) else {
        panic!("captures are expected");
    };
    assert_eq!(captures[0].kind, "gif");
    let id = captures[0].id;
    let Message::CaptureFound { capture } = rig.ask(Message::GetCapture { id }) else {
        panic!("a capture is expected");
    };
    assert_eq!(capture.path, PathBuf::from("made.gif"));
    for refused in [
        Message::GetCapture { id: id + 1 },
        Message::AddCapture {
            kind: "film".into(),
            path: "x".into(),
            source: None,
        },
    ] {
        assert!(matches!(rig.ask(refused), Message::Rejected { .. }));
    }
    let Message::Tools(tools) = rig.ask(Message::GetTools) else {
        panic!("tools are expected");
    };
    assert_eq!(tools.encoder, "libx264");
}

#[test]
fn an_ordinary_screenshot_opens_no_window() {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.press(Action::Screenshot);
    rig.finish();
    rig.at(2000);
    rig.finish();
    assert_eq!(rig.saved().len(), 1);
    assert!(rig.seen().opened.is_empty());
}

fn still_rig() -> Rig {
    let mut rig = Rig::new(anime(false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    rig
}

fn playing_rig() -> Rig {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play([100, 200, 300, 400, 500, 600]);
    rig
}

fn adopt(rig: &mut Rig, settings: Settings) {
    let toml = settings.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
}

#[test]
fn a_click_before_the_candidates_are_ready_opens_the_editor_once_they_are() {
    for immediately in [false, true] {
        let mut rig = playing_rig();
        let edit_mode = if immediately {
            animemoria_core::EditMode::Immediately
        } else {
            animemoria_core::EditMode::Later
        };
        adopt(
            &mut rig,
            Settings {
                edit_mode,
                ..Settings::default()
            },
        );
        rig.press(Action::Screenshot);
        rig.finish();
        rig.resident.dispatch(Event::Input(Input::Open(1)));
        rig.choose(TrayItem::Recent(1));
        assert_eq!(
            rig.ask(Message::ShowEditor { capture: Some(1) }),
            Message::Accepted
        );
        assert!(rig.seen().opened.is_empty());
        rig.play((7..=16).map(|tick| tick * 100));
        assert!(rig.seen().opened.is_empty());
        rig.finish();
        assert_eq!(rig.seen().opened, [Screen::Capture(1)]);
        rig.resident.dispatch(Event::Input(Input::Open(1)));
        assert_eq!(rig.seen().opened.len(), 2);
    }
}

#[test]
fn candidates_are_collected_after_the_configured_time() {
    let mut rig = playing_rig();
    adopt(
        &mut rig,
        Settings {
            candidate_seconds: 3.0,
            ..Settings::default()
        },
    );
    rig.press(Action::Screenshot);
    rig.finish();
    let manifest = rig.layout.cache.join("1").join("candidates.json");
    rig.play((7..=33).map(|tick| tick * 100));
    assert!(rig.inbox.recv_timeout(Duration::from_millis(200)).is_err());
    assert!(!manifest.exists());
    rig.play((34..=36).map(|tick| tick * 100));
    rig.finish();
    let text = std::fs::read(manifest).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&text).unwrap();
    let offsets: Vec<i64> = manifest["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|frame| frame["offset_micros"].as_i64().unwrap())
        .collect();
    assert!(offsets[0] == -300_000, "{offsets:?}");
    assert!(offsets.last() == Some(&3_000_000), "{offsets:?}");
}

#[test]
fn a_deleted_capture_leaves_the_history_the_tray_and_the_cache_but_not_the_disk() {
    let mut rig = still_rig();
    rig.press(Action::Screenshot);
    rig.finish();
    rig.at(2000);
    rig.finish();
    let picture = rig.saved().remove(0);
    let cache = rig.layout.cache.join("1");
    assert!(cache.exists());
    assert_eq!(rig.seen().menus.last().unwrap().recent.len(), 1);
    assert_eq!(rig.ask(Message::DeleteCapture { id: 1 }), Message::Accepted);
    rig.finish();
    assert!(!cache.exists());
    assert!(picture.exists());
    assert!(rig.saved().is_empty());
    assert!(rig.seen().menus.last().unwrap().recent.is_empty());
    assert_eq!(rig.ask(Message::DeleteCapture { id: 1 }), Message::Accepted);
    assert_eq!(rig.seen().notices.len(), 1);
}
