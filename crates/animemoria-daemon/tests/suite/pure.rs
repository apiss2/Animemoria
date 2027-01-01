use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use animemoria_core::Action;
use animemoria_daemon::{
    Browser, Command, InvalidArguments, Layout, TrayItem, TrayPicture, command, shortcut_conflict,
};

#[test]
fn creates_every_folder_it_writes_into() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    let layout = Layout::new(&at("config"), &at("data"), &at("pictures"));
    layout.create().unwrap();
    layout.create().unwrap();
    assert!(layout.settings.parent().unwrap().is_dir());
    assert!(layout.cache.is_dir() && layout.logs.is_dir());
}

#[test]
fn every_browser_is_given_a_manifest_that_admits_the_extension() {
    for browser in Browser::ALL {
        let manifest: serde_json::Value =
            serde_json::from_str(&browser.manifest(Path::new("host.exe"))).unwrap();
        assert_eq!(manifest["name"], "dev.animemoria.host");
        assert_eq!(manifest["path"], "host.exe");
        let key = if browser == Browser::Firefox {
            "allowed_extensions"
        } else {
            "allowed_origins"
        };
        assert_eq!(manifest[key].as_array().unwrap().len(), 1);
        assert!(browser.registry_key().ends_with("dev.animemoria.host"));
    }
}

#[test]
fn tray_items_survive_their_menu_ids() {
    let commands = TrayItem::COMMANDS.map(|(item, _)| item);
    for item in commands.into_iter().chain([TrayItem::Recent(42)]) {
        assert_eq!(TrayItem::parse(&item.id()), Some(item));
    }
    for unknown in ["", "recent:", "recent:x", "open"] {
        assert_eq!(TrayItem::parse(unknown), None);
    }
}

#[test]
fn reads_the_command_from_the_arguments() {
    let parse = |words: &[&str]| command(words.iter().map(OsString::from));
    let home = Some(PathBuf::from("dir"));
    assert_eq!(parse(&[]), Ok(Command::Resident { home: None }));
    assert_eq!(
        parse(&["--home", "dir"]),
        Ok(Command::Resident { home: home.clone() })
    );
    assert_eq!(
        parse(&["--delete-telemetry"]),
        Ok(Command::DeleteTelemetry { home: None })
    );
    for words in [
        ["--delete-telemetry", "--home", "dir"],
        ["--home", "dir", "--delete-telemetry"],
    ] {
        let delete = Command::DeleteTelemetry { home: home.clone() };
        assert_eq!(parse(&words), Ok(delete), "{words:?}");
    }
    for words in [
        &["--home"][..],
        &["dir"],
        &["--other", "dir"],
        &[""],
        &["--home", "dir", "more"],
        &["--home", "dir", "--home", "dir"],
        &["--delete-telemetry", "--delete-telemetry"],
    ] {
        assert_eq!(parse(words), Err(InvalidArguments), "{words:?}");
    }
}

#[test]
fn names_the_shortcuts_another_program_holds() {
    let wanted = BTreeMap::from([
        (Action::Screenshot, "Ctrl+Shift+S".to_owned()),
        (Action::SaveReplay, "Ctrl+Shift+R".to_owned()),
    ]);
    let both = [Action::Screenshot, Action::SaveReplay];
    assert_eq!(
        shortcut_conflict(&wanted, &both),
        "他のアプリが使用中です: Ctrl+Shift+S, Ctrl+Shift+R"
    );
    assert_eq!(
        shortcut_conflict(&wanted, &[Action::SaveReplay]),
        "他のアプリが使用中です: Ctrl+Shift+R"
    );
}

#[test]
fn each_tray_icon_is_one_color_on_a_clear_background() {
    for (png, size, color) in [
        (
            include_bytes!("../../../../assets/tray-macos.png").as_slice(),
            36,
            [0, 0, 0],
        ),
        (
            include_bytes!("../../../../assets/tray-windows.png").as_slice(),
            32,
            [255, 107, 26],
        ),
    ] {
        let picture = TrayPicture::decode(png).unwrap();
        assert_eq!((picture.width, picture.height), (size, size));
        assert_eq!(picture.rgba.len(), (size * size * 4) as usize);
        let pixels = picture.rgba.as_chunks::<4>().0;
        assert_eq!(pixels[0][3], 0);
        assert!(pixels.iter().any(|pixel| pixel[3] == 255));
        assert!(
            pixels
                .iter()
                .filter(|pixel| pixel[3] == 255)
                .all(|pixel| pixel[..3] == color)
        );
    }
}

#[test]
fn a_tray_icon_that_is_not_a_picture_is_refused() {
    assert!(TrayPicture::decode(b"").is_err());
    assert!(TrayPicture::decode(b"not a picture").is_err());
}
