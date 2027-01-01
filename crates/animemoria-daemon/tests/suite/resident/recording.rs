use super::*;

#[test]
fn saves_a_replay_while_it_keeps_recording_and_after_a_pause() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
    rig.play((1..=20).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.play((21..=30).map(|step| step * 100));
    rig.finish();
    let first = rig.saved().remove(0);
    assert!(first.metadata().unwrap().len() > 1000);
    assert_eq!(rig.seen().notices.last().unwrap(), "リプレイを保存しました");
    assert_eq!(rig.seen().offered.last(), Some(&Some(1)));

    rig.set_windows(anime(false));
    rig.at(4100);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Holding {
            window: 1,
            since: ms(4100)
        }
    );
    assert!(rig.capturing());
    rig.press(Action::SaveReplay);
    rig.finish();
    assert_eq!(rig.saved().len(), 2);
    assert_eq!(rig.seen().statuses.last().unwrap(), "リプレイ保持中");

    rig.at(4100 + 5 * 60 * 1000);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().statuses.last().unwrap(), "待機中");
}

#[test]
fn records_from_the_first_press_to_the_second_even_without_sound() {
    let mut rig = Rig::new(anime(false));
    rig.at(0);
    assert!(!rig.capturing());
    rig.choose(TrayItem::Record);
    assert!(rig.capturing());
    assert_eq!(rig.seen().overlays, ["録画開始"]);
    rig.play((1..=30).map(|step| step * 100));
    let state = rig.ask(Message::GetState);
    let Message::State(state) = state else {
        panic!("{state:?}");
    };
    assert_eq!(state.recording_seconds, Some(2));
    assert_eq!(rig.seen().statuses.last().unwrap(), "録画中 0:02");
    rig.choose(TrayItem::Record);
    assert_eq!(rig.seen().overlays.last().unwrap(), "busy 録画を保存中");
    rig.play([3100, 3200, 3300, 3400, 3500, 3600, 3700, 3800]);
    rig.finish();
    assert_eq!(
        rig.seen().overlays,
        ["録画開始", "busy 録画を保存中", "hide"]
    );
    assert_eq!(rig.seen().notices, ["録画を保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((2.4..=3.6).contains(&length), "{length}");
}

#[test]
fn the_start_of_a_recording_can_reach_back_into_what_is_held() {
    let mut rig = Rig::new(anime(true));
    let settings = Settings {
        record_lead_seconds: 2,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    rig.ask(Message::UpdateSettings { toml });
    rig.at(0);
    rig.play((1..=30).map(|step| step * 100));
    rig.choose(TrayItem::Record);
    rig.play((31..=45).map(|step| step * 100));
    rig.choose(TrayItem::Record);
    rig.play([4600, 4700, 4800, 4900, 5000, 5100, 5200, 5300]);
    rig.finish();
    let length = duration_of(&rig.saved()[0]);
    assert!((3.0..=4.2).contains(&length), "{length}");
}

#[test]
fn a_recording_stops_by_itself_after_sixty_seconds() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Record);
    rig.play((1..=625).map(|step| step * 100));
    assert!(
        rig.seen()
            .overlays
            .contains(&"busy 録画を保存中".to_owned())
    );
    rig.finish();
    let length = duration_of(&rig.saved()[0]);
    assert!((59.0..=61.0).contains(&length), "{length}");
}

#[test]
fn closing_the_window_saves_the_running_recording() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Record);
    rig.play((1..=20).map(|step| step * 100));
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Closed);
    rig.set_windows(Vec::new());
    rig.at(2100);
    rig.finish();
    assert_eq!(rig.saved().len(), 1);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
}

#[test]
fn a_window_that_disappears_between_checks_saves_the_running_recording() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Record);
    rig.play((1..=20).map(|step| step * 100));
    rig.set_windows(Vec::new());
    rig.at(3100);
    rig.finish();
    assert_eq!(
        rig.seen().overlays,
        ["録画開始", "busy 録画を保存中", "hide"]
    );
    assert_eq!(rig.seen().notices, ["録画を保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((1.5..=2.5).contains(&length), "{length}");
    assert!(!rig.capturing());
}

#[test]
fn saving_on_an_idle_silent_window_starts_holding_it_until_the_picture_rests() {
    let mut rig = Rig::new(anime(false));
    rig.press(Action::SaveReplay);
    assert_eq!(rig.seen().notices, ["リプレイの保持を開始しました"]);
    rig.play([100, 200]);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 1 }
    );
    rig.at(200 + 5 * 60 * 1000);
    rig.at(1300 + 5 * 60 * 1000);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
    rig.set_windows(Vec::new());
    rig.at(2400 + 5 * 60 * 1000);
    rig.press(Action::SaveReplay);
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "保存できるリプレイがありません"
    );
}

#[test]
fn a_closed_window_releases_the_capture() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Closed);
    rig.set_windows(Vec::new());
    rig.at(100);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
}

#[test]
fn a_window_that_disappears_between_checks_releases_the_capture() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.set_windows(Vec::new());
    rig.at(1100);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    assert!(!rig.capturing());
}

#[test]
fn a_capture_failure_is_reported_and_retried_later() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Failed(CaptureError::Platform("lost".into())));
    rig.at(100);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["キャプチャが停止しました"]);
    rig.at(2000);
    assert!(!rig.capturing());
    rig.at(6000);
    assert!(rig.capturing());
}

#[test]
fn an_encoder_that_cannot_run_stops_the_recording_until_the_retry() {
    let mut rig = Rig::encoding_with(anime(true), "animemoria-no-such-ffmpeg");
    rig.at(0);
    rig.play([100]);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["録画が停止しました"]);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
    rig.at(6000);
    assert!(rig.capturing());
}

#[test]
fn a_refused_start_leaves_nothing_running() {
    let mut rig = Rig::new(anime(true));
    rig.fake.world.lock().unwrap().refuse_audio = true;
    rig.at(0);
    assert!(!rig.capturing());
    assert_eq!(rig.seen().notices, ["キャプチャを開始できません"]);
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
}

fn change_bitrate(rig: &mut Rig) {
    let settings = Settings {
        bitrate_mbps: 24,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
}

#[test]
fn a_new_bitrate_saves_the_running_recording_to_its_end() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Record);
    rig.play((1..=20).map(|step| step * 100));
    change_bitrate(&mut rig);
    rig.finish();
    assert_eq!(
        rig.seen().overlays,
        ["録画開始", "busy 録画を保存中", "hide"]
    );
    assert_eq!(rig.seen().notices, ["録画を保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((1.9..=2.2).contains(&length), "{length}");

    rig.play((21..=50).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.play([5100, 5200, 5300, 5400, 5500, 5600, 5700, 5800]);
    rig.finish();
    assert_eq!(rig.seen().notices.last().unwrap(), "リプレイを保存しました");
    let length = duration_of(&rig.saved()[0]);
    assert!((2.4..=3.4).contains(&length), "{length}");
}

#[test]
fn a_new_bitrate_keeps_a_replay_that_is_still_being_written() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play((1..=20).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    change_bitrate(&mut rig);
    rig.finish();
    assert_eq!(rig.seen().notices, ["リプレイを保存しました"]);
    let length = duration_of(&rig.saved()[0]);
    assert!((1.9..=2.2).contains(&length), "{length}");
}

#[test]
fn the_spinner_stays_until_the_last_of_the_overlapping_saves_has_ended() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play((1..=20).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.choose(TrayItem::Record);
    rig.play((21..=30).map(|step| step * 100));
    rig.choose(TrayItem::Record);
    rig.play((31..=40).map(|step| step * 100));
    rig.finish();
    assert!(!rig.seen().overlays.contains(&"hide".to_owned()));
    assert!(rig.seen().overlays.last().unwrap().starts_with("busy "));
    rig.finish();
    let overlays = rig.seen().overlays.clone();
    assert_eq!(overlays.last().unwrap(), "hide");
    let mut notices = rig.seen().notices.clone();
    notices.sort();
    assert_eq!(notices, ["リプレイを保存しました", "録画を保存しました"]);
}

#[test]
fn a_save_that_fails_takes_the_spinner_away_and_reports_the_failure() {
    let mut rig = Rig::new(anime(true));
    let pictures = rig.home.path().join("pictures");
    std::fs::remove_dir_all(&pictures).ok();
    std::fs::write(&pictures, "not a folder").unwrap();
    rig.at(0);
    rig.play((1..=20).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.play((21..=30).map(|step| step * 100));
    rig.finish();
    assert_eq!(rig.seen().overlays, ["busy リプレイを保存中", "hide"]);
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "リプレイを保存できません"
    );
}
