use std::io;
use std::path::Path;

use animemoria_daemon::Browser;
use winsafe as w;
use winsafe::co;

pub fn register(manifests: &Path) -> io::Result<()> {
    const HOST_PROGRAM: &str = "animemoria-native-host.exe";
    let host = std::env::current_exe()?.with_file_name(HOST_PROGRAM);
    if !host.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(manifests)?;
    Browser::ALL
        .into_iter()
        .try_for_each(|browser| publish(browser, manifests, &host))
}

fn publish(browser: Browser, manifests: &Path, host: &Path) -> io::Result<()> {
    let manifest = manifests.join(browser.manifest_name());
    std::fs::write(&manifest, browser.manifest(host))?;
    point(&browser.registry_key(), &manifest).map_err(io::Error::other)
}

fn point(key: &str, manifest: &Path) -> w::SysResult<()> {
    let (key, _) = w::HKEY::CURRENT_USER.RegCreateKeyEx(
        key,
        None,
        co::REG_OPTION::NON_VOLATILE,
        co::KEY::WRITE,
        None,
    )?;
    key.RegSetValueEx(
        None,
        w::RegistryValue::Sz(manifest.to_string_lossy().into_owned()),
    )
}
