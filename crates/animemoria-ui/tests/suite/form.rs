use animemoria_core::{Action, Appearance, AspectSetting, EditMode, Settings};
use animemoria_ui::{Form, FormError};

fn form() -> Form {
    Form::new(&Settings::default())
}

#[test]
fn an_untouched_form_keeps_the_settings() {
    let settings = Settings {
        delay_seconds: 0.35,
        record_lead_seconds: 3,
        replay_seconds: 60,
        edit_mode: EditMode::Immediately,
        aspect: AspectSetting::Standard,
        theme: Appearance::Light,
        candidate_seconds: 3.0,
        delete_source_on_save: false,
        ..Settings::default()
    };
    assert_eq!(Form::new(&settings).apply(&settings), Ok(settings));
}

#[test]
fn slider_positions_are_rounded_to_stored_values() {
    let edited = Form {
        save_root: "  Captures  ".into(),
        replay_seconds: 29.6,
        bitrate_mbps: 24,
        candidate_seconds: 2.0,
        delete_source_on_save: false,
        theme: Appearance::Light,
        ..form()
    };
    let applied = edited.apply(&Settings::default()).unwrap();
    assert_eq!(applied.save_root.to_str(), Some("Captures"));
    assert_eq!(applied.replay_seconds, 30);
    assert_eq!(applied.bitrate_mbps, 24);
    assert_eq!(applied.candidate_seconds, 2.0);
    assert!(!applied.delete_source_on_save);
    assert_eq!(applied.theme, Appearance::Light);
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
    let screenshot = twice.shortcuts[&Action::Screenshot].clone();
    twice.shortcuts.insert(Action::SaveReplay, screenshot);
    assert!(matches!(apply(twice), Err(FormError::DuplicateShortcut(_))));

    let long = Form {
        replay_seconds: 61.0,
        ..form()
    };
    assert_eq!(apply(long), Err(FormError::OutOfRange("replay_seconds")));
}

#[test]
fn only_the_listed_bitrates_can_be_applied() {
    let with = |bitrate_mbps| {
        let form = Form {
            bitrate_mbps,
            ..form()
        };
        form.apply(&Settings::default())
            .map(|settings| settings.bitrate_mbps)
    };
    for preset in Settings::BITRATES_MBPS {
        assert_eq!(with(preset), Ok(preset));
    }
    for refused in [0, 11, 20, 51] {
        assert_eq!(
            with(refused),
            Err(FormError::OutOfRange("bitrate_mbps")),
            "{refused}"
        );
    }
}

#[test]
fn the_statistics_switch_keeps_the_configured_endpoint() {
    let current = Settings {
        telemetry_endpoint: Some("http://localhost:8787".into()),
        ..Settings::default()
    };
    let edited = Form {
        telemetry_enabled: false,
        ..Form::new(&current)
    };
    let applied = edited.apply(&current).unwrap();
    assert!(!applied.telemetry_enabled);
    assert_eq!(applied.telemetry_endpoint, current.telemetry_endpoint);
}
