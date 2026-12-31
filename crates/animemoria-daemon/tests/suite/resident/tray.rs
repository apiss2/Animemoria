use super::*;

#[test]
fn recording_from_the_tray_takes_the_held_window_when_no_window_has_focus() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.play([100, 200]);
    rig.set_windows(vec![window(1, "anime", false, false)]);
    rig.at(1300);
    assert!(matches!(
        rig.resident.replay_state(),
        ReplayState::Holding { .. }
    ));
    rig.choose(TrayItem::Record);
    assert_eq!(rig.seen().overlays, ["録画開始"]);
}

#[test]
fn opens_the_screen_on_request_and_releases_everything_on_quit() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    rig.choose(TrayItem::Settings);
    rig.ask(Message::ShowEditor { capture: None });
    rig.ask(Message::ShowEditor { capture: Some(7) });
    assert_eq!(
        rig.seen().opened,
        [Screen::Settings, Screen::Settings, Screen::Capture(7)]
    );
    assert!(matches!(
        rig.ask(Message::Accepted),
        Message::Rejected { .. }
    ));
    let flow = rig
        .resident
        .dispatch(Event::Input(Input::Tray(TrayItem::Quit)));
    assert_eq!(flow, Flow::Quit);
    assert!(!rig.capturing());
}

#[test]
fn the_resident_loop_serves_events_until_told_to_quit() {
    let rig = Rig::new(Vec::new());
    let (events, inbox) = channel();
    let (reply, answer) = channel();
    events
        .send(Event::Request(Message::GetState, reply))
        .unwrap();
    events
        .send(Event::Input(Input::Tray(TrayItem::Quit)))
        .unwrap();
    run(rig.resident, &inbox);
    assert!(matches!(answer.recv().unwrap(), Message::State(_)));
}

#[test]
fn the_tray_lists_recent_captures_and_opens_their_editor() {
    let mut rig = Rig::new(Vec::new());
    for number in 1..=10 {
        let path = rig
            .home
            .path()
            .join(format!("pictures/Animemoria/作品/第{number}話/a.gif"));
        rig.ask(Message::AddCapture {
            kind: "gif".into(),
            path,
            source: None,
        });
    }
    let recent = rig.seen().menus.last().unwrap().recent.clone();
    assert_eq!(recent.len(), 8);
    let Recent { capture, label } = recent[0].clone();
    assert_eq!(Path::new(&label), Path::new("作品/第10話/a.gif"));
    rig.choose(TrayItem::Recent(capture));
    rig.resident.dispatch(Event::Input(Input::Open(capture)));
    assert_eq!(
        rig.seen().opened,
        [Screen::Capture(capture), Screen::Capture(capture)]
    );
}

#[test]
fn a_capture_outside_the_save_folder_is_listed_by_its_name() {
    let mut rig = Rig::new(Vec::new());
    rig.ask(Message::AddCapture {
        kind: "gif".into(),
        path: "elsewhere/made.gif".into(),
        source: None,
    });
    assert_eq!(rig.seen().menus.last().unwrap().recent[0].label, "made.gif");
}

#[test]
fn the_save_folder_is_revealed_from_the_tray() {
    let mut rig = Rig::new(Vec::new());
    rig.choose(TrayItem::OpenFolder);
    let folder = rig.home.path().join("pictures").join("Animemoria");
    assert_eq!(rig.seen().revealed, std::slice::from_ref(&folder));
    assert!(folder.is_dir());
}

#[test]
fn a_save_folder_that_cannot_be_made_is_reported_and_kept_as_the_problem() {
    let mut rig = Rig::new(anime(true));
    std::fs::create_dir_all(&rig.layout.pictures).unwrap();
    std::fs::write(rig.layout.pictures.join("Animemoria"), "a file").unwrap();
    rig.choose(TrayItem::OpenFolder);
    assert_eq!(rig.seen().notices, ["フォルダを開けません"]);
    rig.at(0);
    rig.play((1..=40).map(|step| step * 100));
    rig.press(Action::SaveReplay);
    rig.finish();
    assert_eq!(
        rig.seen().notices.last().unwrap(),
        "リプレイを保存できません"
    );
    let Message::State(state) = rig.ask(Message::GetState) else {
        panic!("no state");
    };
    assert!(
        state
            .problem
            .unwrap()
            .starts_with("リプレイを保存できません: ")
    );
    rig.choose(TrayItem::Record);
    rig.play((41..=80).map(|step| step * 100));
    rig.choose(TrayItem::Record);
    rig.play((81..=90).map(|step| step * 100));
    rig.finish();
    assert_eq!(rig.seen().notices.last().unwrap(), "録画を保存できません");
}

#[test]
fn a_screen_that_cannot_be_opened_is_reported() {
    let mut rig = Rig::new(Vec::new());
    rig.seen().refuse_screens = true;
    rig.choose(TrayItem::Settings);
    assert_eq!(rig.seen().notices, ["画面を開けません"]);
}
