use super::*;

const SILENT: u64 = 1;
const ANIME: u64 = 2;

fn desktop(front: u64, anime_audible: bool) -> Vec<WindowInfo> {
    vec![
        window(SILENT, "Finder", false, front == SILENT),
        window(ANIME, "作品M 第4話 - Player", anime_audible, front == ANIME),
    ]
}

fn holding_the_silent_window() -> Rig {
    let mut rig = Rig::new(desktop(SILENT, false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    rig.press(Action::SaveReplay);
    rig.play([100, 200, 300, 1100]);
    assert_eq!(running(&rig), Some(SILENT));
    rig
}

fn running(rig: &Rig) -> Option<u64> {
    match rig.resident.replay_state() {
        ReplayState::Running { window } => Some(window),
        _ => None,
    }
}

fn taken_from_the_anime(rig: &mut Rig) -> bool {
    rig.press(Action::Screenshot);
    rig.finish();
    let folder = rig.home.path().join("pictures/Animemoria/作品M/第4話");
    rig.saved()[0].parent() == Some(folder.as_path())
}

#[test]
fn sound_from_another_window_ends_the_hold_on_a_silent_one() {
    let mut rig = holding_the_silent_window();
    rig.set_windows(desktop(SILENT, true));
    rig.at(2200);
    assert_eq!(running(&rig), Some(ANIME));
    assert!(taken_from_the_anime(&mut rig));

    rig.set_windows(desktop(SILENT, false));
    rig.at(3300);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { window: ANIME, .. }
    ));
}

#[test]
fn reported_playback_in_another_window_ends_the_hold_on_a_silent_one() {
    let mut rig = holding_the_silent_window();
    rig.hear(PlaybackReport {
        window_title: "作品M".into(),
        ..watching(true)
    });
    rig.at(2200);
    assert_eq!(running(&rig), Some(ANIME));
    rig.choose(TrayItem::Record);
    rig.play([2300, 2400, 2500]);
    assert_eq!(running(&rig), Some(ANIME));
}

#[test]
fn saving_the_replay_ends_the_hold() {
    let mut rig = holding_the_silent_window();
    rig.press(Action::SaveReplay);
    rig.at(2200);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { window: SILENT, .. }
    ));
    rig.finish();
    assert_eq!(rig.seen().notices.last().unwrap(), "リプレイを保存しました");
}

#[test]
fn a_screenshot_takes_the_front_window_rather_than_the_held_one() {
    let mut rig = holding_the_silent_window();
    rig.set_windows(desktop(ANIME, false));
    assert!(taken_from_the_anime(&mut rig));
    rig.at(2200);
    assert_eq!(running(&rig), Some(SILENT));
}

#[test]
fn a_recording_stays_on_its_window_until_it_is_stopped() {
    let mut rig = Rig::new(desktop(SILENT, false));
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.at(0);
    rig.choose(TrayItem::Record);
    rig.play([100, 200, 300]);
    rig.set_windows(desktop(SILENT, true));
    rig.play([1100, 1200]);
    assert_eq!(running(&rig), Some(SILENT));
    assert!(!taken_from_the_anime(&mut rig));
    rig.press(Action::SaveReplay);
    rig.play([2200, 2300]);
    assert_eq!(running(&rig), Some(SILENT));
    rig.choose(TrayItem::Record);
    rig.play([2400]);
    rig.at(3300);
    assert_eq!(running(&rig), Some(ANIME));
}
