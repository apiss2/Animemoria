use super::*;

#[test]
fn registers_the_screenshot_and_replay_shortcuts() {
    let rig = Rig::new(Vec::new());
    assert_eq!(rig.seen().registrations, [Settings::default().shortcuts]);
}

#[test]
fn settings_from_the_screen_take_effect_at_once() {
    let mut rig = Rig::new(anime(true));
    rig.at(0);
    let answer = rig.ask(Message::GetSettings);
    let Message::CurrentSettings { toml } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(Settings::from_toml(&toml).unwrap(), Settings::default());

    let mut next = Settings {
        replay_seconds: 30,
        ..Settings::default()
    };
    next.shortcuts
        .insert(Action::Screenshot, "Ctrl+Alt+P".into());
    let toml = next.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
    assert_eq!(Settings::load(&rig.layout.settings).unwrap(), next);
    assert_eq!(rig.seen().registrations.len(), 2);

    rig.seen().refuse_shortcuts = true;
    let toml = Settings::default().to_toml().unwrap();
    let refused = rig.ask(Message::UpdateSettings { toml });
    assert_eq!(
        refused,
        Message::Rejected {
            reason: "taken".into()
        }
    );
    assert_eq!(Settings::load(&rig.layout.settings).unwrap(), next);

    let toml = "replay_seconds = 600".to_owned();
    let invalid = rig.ask(Message::UpdateSettings { toml });
    assert!(matches!(invalid, Message::Rejected { .. }));
}

#[test]
fn a_changed_settings_file_is_reloaded() {
    let mut rig = Rig::new(Vec::new());
    let next = Settings {
        delay_seconds: 0.3,
        ..Settings::default()
    };
    next.save(&rig.layout.settings).unwrap();
    assert_eq!(rig.ask(Message::SettingsChanged), Message::Accepted);
    let answer = rig.ask(Message::GetSettings);
    assert_eq!(
        answer,
        Message::CurrentSettings {
            toml: next.to_toml().unwrap()
        }
    );
    std::fs::write(&rig.layout.settings, "broken = [").unwrap();
    let rejected = rig.ask(Message::SettingsChanged);
    assert!(matches!(rejected, Message::Rejected { .. }));
    assert!(rig.home.path().exists());
}

#[test]
fn a_shortcut_that_cannot_be_registered_is_shown_as_a_problem() {
    let mut rig = Rig::new(Vec::new());
    rig.seen().refuse_shortcuts = true;
    let mut next = Settings::default();
    next.shortcuts
        .insert(Action::Screenshot, "Ctrl+Alt+P".into());
    let toml = next.to_toml().unwrap();
    assert!(matches!(
        rig.ask(Message::UpdateSettings { toml }),
        Message::Rejected { .. }
    ));
}

#[test]
fn an_unrelated_change_is_accepted_while_a_shortcut_is_taken() {
    let mut rig = Rig::new(Vec::new());
    rig.seen().refuse_shortcuts = true;
    let next = Settings {
        bitrate_mbps: 24,
        ..Settings::default()
    };
    let toml = next.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
}

#[test]
fn shortcuts_are_released_while_held_and_restored_afterwards() {
    let mut rig = Rig::new(Vec::new());
    let held = Message::HoldShortcuts { held: true };
    let released = Message::HoldShortcuts { held: false };
    assert_eq!(rig.ask(held), Message::Accepted);
    assert_eq!(rig.ask(released.clone()), Message::Accepted);
    let registrations = rig.seen().registrations.clone();
    assert_eq!(
        registrations[1..],
        [Default::default(), Settings::default().shortcuts]
    );
    rig.seen().refuse_shortcuts = true;
    assert!(matches!(rig.ask(released), Message::Rejected { .. }));
}
