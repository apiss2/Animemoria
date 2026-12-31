use std::path::Path;

use animemoria_daemon::Browser;

fn manifest(support: &Path, browser: Browser) -> serde_json::Value {
    let path = support
        .join(browser.support_directory())
        .join("dev.animemoria.host.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn points_every_browser_at_a_copy_outside_the_build_folder() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    std::fs::write(at("animemoria-native-host"), "first").unwrap();
    for content in ["first", "second"] {
        std::fs::write(at("animemoria-native-host"), content).unwrap();
        Browser::register_in(&at("support"), &at("data"), &at("animemoria-native-host")).unwrap();
        let copy = at("data").join("animemoria-native-host");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), content);
        for browser in Browser::ALL {
            assert_eq!(
                manifest(&at("support"), browser)["path"],
                copy.to_str().unwrap()
            );
        }
    }
    let chrome = manifest(&at("support"), Browser::Chrome);
    assert!(chrome["allowed_origins"].is_array());
    let firefox = manifest(&at("support"), Browser::Firefox);
    assert!(firefox["allowed_extensions"].is_array());
}

#[test]
fn registers_nothing_without_the_host_program() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    Browser::register_in(&at("support"), &at("data"), &at("missing")).unwrap();
    assert!(!at("support").exists() && !at("data").exists());
}

#[test]
fn reports_a_copy_that_cannot_be_made() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    std::fs::write(at("host"), "x").unwrap();
    std::fs::write(at("data"), "not a folder").unwrap();
    assert!(Browser::register_in(&at("support"), &at("data"), &at("host")).is_err());
    assert!(!at("support").exists());
}

#[test]
fn a_browser_that_refuses_does_not_keep_the_others_unregistered() {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    std::fs::write(at("host"), "x").unwrap();
    std::fs::create_dir_all(at("support")).unwrap();
    std::fs::write(at("support/Google"), "not a folder").unwrap();
    assert!(Browser::register_in(&at("support"), &at("data"), &at("host")).is_err());
    for browser in [Browser::Edge, Browser::Firefox] {
        assert_eq!(
            manifest(&at("support"), browser)["name"],
            "dev.animemoria.host"
        );
    }
}

#[test]
fn each_browser_reads_the_connection_from_its_own_registry_key() {
    let keys = Browser::ALL.map(Browser::registry_key);
    assert_eq!(
        keys,
        [
            r"Software\Google\Chrome\NativeMessagingHosts\dev.animemoria.host",
            r"Software\Microsoft\Edge\NativeMessagingHosts\dev.animemoria.host",
            r"Software\Mozilla\NativeMessagingHosts\dev.animemoria.host",
        ]
    );
}

#[test]
fn the_windows_uninstaller_removes_every_key_the_browsers_read() {
    let installer = include_str!("../../../../packaging/windows/installer.iss")
        .replace("{#HostName}", "dev.animemoria.host");
    for browser in Browser::ALL {
        let removed = format!(r#"Subkey: "{}""#, browser.registry_key());
        assert!(
            installer
                .lines()
                .any(|line| line.contains(&removed) && line.contains("uninsdeletekey")),
            "{removed}"
        );
    }
}
