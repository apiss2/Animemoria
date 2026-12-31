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
    rig.play([700, 800, 900, 1000]);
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
    rig.at(1000);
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
    rig.at(1000);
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
    rig.at(1000);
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
    rig.at(1000);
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
    rig.at(1000);
    rig.finish();
    assert_eq!(rig.saved().len(), 1);
    assert!(rig.seen().opened.is_empty());
}
