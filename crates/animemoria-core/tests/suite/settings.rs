use animemoria_core::{Action, Appearance, AspectSetting, EditMode, Settings, SettingsError};

fn parse(text: &str) -> Result<Settings, SettingsError> {
    Settings::from_toml(text)
}

#[test]
fn defaults_match_the_specification() {
    let settings = parse("").unwrap();
    assert_eq!(settings, Settings::default());
    assert_eq!(settings.delay_seconds, 0.15);
    assert_eq!(settings.replay_seconds, 15);
    assert_eq!(settings.bitrate_mbps, 16);
    assert_eq!(settings.aspect, AspectSetting::Auto);
    assert_eq!(settings.edit_mode, EditMode::Later);
    assert_eq!(
        settings.shortcuts,
        [
            (Action::Screenshot, "Ctrl+Shift+S".to_owned()),
            (Action::SaveReplay, "Ctrl+Shift+R".to_owned()),
        ]
        .into()
    );
}

#[test]
fn accepts_the_limits_and_rejects_values_beyond_them() {
    for valid in [
        "delay_seconds = 0.0",
        "delay_seconds = 0.5",
        "replay_seconds = 5",
        "replay_seconds = 60",
        "bitrate_mbps = 12",
        "bitrate_mbps = 16",
        "bitrate_mbps = 24",
        "bitrate_mbps = 36",
        "bitrate_mbps = 50",
    ] {
        assert!(parse(valid).is_ok(), "{valid}");
    }
    for invalid in [
        "delay_seconds = -0.01",
        "delay_seconds = 0.51",
        "delay_seconds = nan",
        "replay_seconds = 4",
        "replay_seconds = 61",
        "bitrate_mbps = 11",
        "bitrate_mbps = 13",
        "bitrate_mbps = 20",
        "bitrate_mbps = 49",
        "bitrate_mbps = 51",
    ] {
        assert!(
            matches!(parse(invalid), Err(SettingsError::OutOfRange(_))),
            "{invalid}"
        );
    }
}

#[test]
fn rejects_unknown_keys_and_broken_text() {
    for text in [
        "replay = 10",
        "aspect = \"cinema\"",
        "replay_seconds =",
        "copy_to_clipboard = false",
        "theme = \"sepia\"",
        "[shortcuts]\ntoggle_recording = \"Ctrl+1\"",
    ] {
        assert!(
            matches!(parse(text), Err(SettingsError::Syntax(_))),
            "{text}"
        );
    }
}

#[test]
fn rejects_a_shortcut_used_twice() {
    let text = "[shortcuts]\nscreenshot = \"Ctrl+1\"\nsave_replay = \"ctrl+1\"";
    assert!(matches!(
        parse(text),
        Err(SettingsError::DuplicateShortcut(_))
    ));
}

#[test]
fn saves_and_loads_the_same_settings() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.toml");
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    let mut settings = Settings {
        save_root: "captures".into(),
        aspect: AspectSetting::Standard,
        edit_mode: EditMode::Immediately,
        theme: Appearance::Dark,
        ..Settings::default()
    };
    settings.shortcuts.insert(Action::Screenshot, "F9".into());
    settings.save(&path).unwrap();
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), settings);
    settings.replay_seconds = 0;
    assert!(settings.save(&path).is_err());
    assert_eq!(Settings::load(&path).unwrap().replay_seconds, 15);
    assert!(Settings::load(folder.path()).is_err());
}
