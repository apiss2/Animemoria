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
    assert_eq!(settings.theme, Appearance::Dark);
    assert_eq!(Appearance::default(), Appearance::Dark);
    let primary = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    assert_eq!(
        settings.shortcuts,
        [
            (Action::Screenshot, format!("{primary}+Shift+S")),
            (Action::SaveReplay, format!("{primary}+Shift+R")),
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
fn only_the_listed_candidate_windows_are_accepted() {
    assert_eq!(parse("").unwrap().candidate_seconds, 1.0);
    assert!(parse("").unwrap().delete_source_on_save);
    assert!(
        !parse("delete_source_on_save = false")
            .unwrap()
            .delete_source_on_save
    );
    for seconds in Settings::CANDIDATE_SECONDS {
        assert!(parse(&format!("candidate_seconds = {seconds:?}")).is_ok());
    }
    for invalid in ["0.0", "0.4", "1.5", "4.0", "-1.0", "nan", "inf"] {
        assert!(
            matches!(
                parse(&format!("candidate_seconds = {invalid}")),
                Err(SettingsError::OutOfRange("candidate_seconds"))
            ),
            "{invalid}"
        );
    }
}

#[test]
fn frames_are_kept_for_both_sides_of_the_window_and_the_delay() {
    for (seconds, delay, kept) in [
        (0.5, 0.0, 1_000),
        (0.5, 0.15, 1_150),
        (1.0, 0.15, 2_150),
        (3.0, 0.5, 6_500),
    ] {
        let settings = Settings {
            candidate_seconds: seconds,
            delay_seconds: delay,
            ..Settings::default()
        };
        assert_eq!(settings.frame_retention().as_millis(), kept, "{seconds}");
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

#[test]
fn statistics_are_on_until_switched_off_and_unaddressed_by_default() {
    assert!(
        !parse("telemetry_enabled = false")
            .unwrap()
            .telemetry_enabled
    );
    let settings = parse("").unwrap();
    assert!(settings.telemetry_enabled);
    assert_eq!(settings.telemetry_endpoint, None);
}

#[test]
fn only_secure_or_local_endpoints_are_accepted() {
    for valid in [
        "https://stats.example.com",
        "https://stats.example.com:8443/",
        "http://127.0.0.1:8787",
        "http://localhost",
    ] {
        let text = format!("telemetry_endpoint = \"{valid}\"");
        assert!(parse(&text).is_ok(), "{valid}");
    }
    for invalid in [
        "",
        "https://",
        "stats.example.com",
        "http://stats.example.com",
        "http://127.0.0.1.example.com",
        "http://localhost@example.com",
        "https://user@example.com",
        "https://example.com/path",
        "https://example.com?key=1",
        "https://example.com:0",
        "https://example.com:+80",
        "https://example.com:65536",
        "ftp://example.com",
    ] {
        let text = format!("telemetry_endpoint = \"{invalid}\"");
        assert!(
            matches!(parse(&text), Err(SettingsError::Endpoint)),
            "{invalid}"
        );
    }
}
