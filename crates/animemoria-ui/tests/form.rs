use animemoria_core::{Action, AspectSetting, EditMode, Settings};
use animemoria_ui::{Form, FormError};

fn form() -> Form {
    Form::new(&Settings::default())
}

#[test]
fn an_untouched_form_keeps_the_settings() {
    let settings = Settings {
        delay_seconds: 0.35,
        replay_seconds: 60,
        edit_mode: EditMode::Immediately,
        aspect: AspectSetting::Standard,
        ..Settings::default()
    };
    assert_eq!(Form::new(&settings).apply(&settings), Ok(settings));
}

#[test]
fn slider_positions_are_rounded_to_stored_values() {
    let edited = Form {
        save_root: "  Captures  ".into(),
        delay_seconds: 0.123_456,
        replay_seconds: 29.6,
        bitrate_mbps: 24.4,
        ..form()
    };
    let applied = edited.apply(&Settings::default()).unwrap();
    assert_eq!(applied.save_root.to_str(), Some("Captures"));
    assert_eq!(applied.delay_seconds, 0.12);
    assert_eq!(applied.replay_seconds, 30);
    assert_eq!(applied.bitrate_mbps, 24);
}

#[test]
fn explains_what_cannot_be_applied() {
    let apply = |form: Form| form.apply(&Settings::default());
    let blank = Form {
        save_root: "  ".into(),
        ..form()
    };
    assert_eq!(apply(blank), Err(FormError::EmptyFolder));

    let mut missing = form();
    missing.shortcuts.insert(Action::SaveReplay, " ".into());
    assert_eq!(
        apply(missing),
        Err(FormError::EmptyShortcut("リプレイ保存"))
    );

    let mut twice = form();
    twice
        .shortcuts
        .insert(Action::SaveReplay, "Ctrl+Shift+S".into());
    assert!(matches!(apply(twice), Err(FormError::DuplicateShortcut(_))));

    let long = Form {
        replay_seconds: 61.0,
        ..form()
    };
    assert_eq!(apply(long), Err(FormError::OutOfRange("replay_seconds")));
}
