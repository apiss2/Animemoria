use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use animemoria_core::Action;
use animemoria_daemon::{
    Browser, InvalidArguments, Layout, TrayItem, home_argument, shortcut_conflict,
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
fn reads_the_home_directory_from_the_arguments() {
    let parse = |words: &[&str]| home_argument(words.iter().map(OsString::from));
    assert_eq!(parse(&[]), Ok(None));
    assert_eq!(parse(&["--home", "dir"]), Ok(Some(PathBuf::from("dir"))));
    assert_eq!(
        parse(&["--home", "dir", "more"]),
        Ok(Some(PathBuf::from("dir")))
    );
    for words in [&["--home"][..], &["dir"], &["--other", "dir"], &[""]] {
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
