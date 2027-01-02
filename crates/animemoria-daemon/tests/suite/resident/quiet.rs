use super::*;

fn refusing() -> Rig {
    let rig = Rig::new(anime(true));
    rig.fake.world.lock().unwrap().refuse_audio = true;
    rig
}

fn attempts(rig: &Rig) -> usize {
    rig.fake.world.lock().unwrap().video.len()
}

fn attempts_at(rig: &mut Rig, second: u64) -> usize {
    rig.at(second * 1000);
    attempts(rig)
}

#[test]
fn a_window_that_cannot_be_captured_is_retried_less_and_less_often() {
    let mut rig = refusing();
    let seen: Vec<usize> = [0, 4, 5, 34, 35, 334, 335, 634, 635]
        .into_iter()
        .map(|second| attempts_at(&mut rig, second))
        .collect();
    assert_eq!(seen, [1, 1, 2, 2, 3, 3, 4, 4, 5]);
    assert!(rig.seen().notices.is_empty());
    assert_eq!(rig.resident.replay_state(), ReplayState::Idle);
}

#[test]
fn a_closed_window_is_forgotten() {
    let mut rig = refusing();
    rig.at(0);
    rig.set_windows(Vec::new());
    rig.at(1000);
    rig.set_windows(anime(true));
    assert_eq!(attempts_at(&mut rig, 2), 2);
}

#[test]
fn doing_something_by_hand_retries_and_says_why_it_failed() {
    let mut rig = refusing();
    rig.at(0);
    rig.press(Action::SaveReplay);
    rig.choose(TrayItem::Record);
    assert_eq!(attempts(&rig), 3);
    assert_eq!(
        rig.seen().notices,
        ["保存できるリプレイがありません", "録画を開始できません"]
    );
}

#[test]
fn a_screenshot_lets_the_window_be_tried_again() {
    let mut rig = refusing();
    rig.at(0);
    rig.fake.world.lock().unwrap().still = Some(126);
    rig.press(Action::Screenshot);
    let tried = attempts(&rig);
    assert_eq!(attempts_at(&mut rig, 1), tried + 1);
}

#[test]
fn another_window_is_followed_while_one_is_resting() {
    let mut rig = refusing();
    rig.at(0);
    rig.fake.world.lock().unwrap().refuse_audio = false;
    let mut windows = anime(true);
    windows.push(window(2, "other", true, false));
    rig.set_windows(windows);
    rig.at(1000);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 2 }
    );
}

#[test]
fn a_passing_failure_to_list_windows_is_silent() {
    let mut rig = Rig::new(anime(true));
    rig.fake.world.lock().unwrap().unlisted = true;
    rig.at(0);
    rig.at(2000);
    assert!(rig.seen().notices.is_empty());
    assert!(!rig.capturing());
}

#[test]
fn a_recording_that_stops_by_itself_is_reported() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Record);
    let sink = rig.fake.world.lock().unwrap().video[0].clone();
    sink.send(CaptureEvent::Failed(CaptureError::Platform("lost".into())));
    rig.at(100);
    assert!(
        rig.seen()
            .notices
            .contains(&"キャプチャが停止しました".to_owned())
    );
}

fn pair(second_process: bool, second_audible: bool) -> Vec<WindowInfo> {
    let mut windows = vec![
        window(1, "作品の再生 - Google Chrome", true, false),
        window(2, "other", second_audible, true),
    ];
    if !second_process {
        windows[1].process_id = windows[0].process_id;
    }
    windows
}

fn paused_browser(second_process: bool) -> Rig {
    let mut rig = Rig::new(pair(second_process, false));
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1000);
    rig.hear(watching(false));
    rig.set_windows(pair(second_process, true));
    rig.at(2100);
    rig
}

#[test]
fn a_pause_is_not_left_for_a_silent_sibling_of_the_same_program() {
    let rig = paused_browser(false);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { window: 1, .. }
    ));
}

#[test]
fn sound_from_another_program_still_takes_over_a_pause() {
    let rig = paused_browser(true);
    assert_eq!(
        rig.resident.replay_state(),
        ReplayState::Running { window: 2 }
    );
}
