use std::io;
use std::path::{Path, PathBuf};

pub const HOST_NAME: &str = "dev.animemoria.host";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Edge,
    Firefox,
}

impl Browser {
    pub const ALL: [Self; 3] = [Self::Chrome, Self::Edge, Self::Firefox];

    pub fn registry_key(self) -> String {
        let vendor = match self {
            Self::Chrome => "Google\\Chrome",
            Self::Edge => "Microsoft\\Edge",
            Self::Firefox => "Mozilla",
        };
        format!("Software\\{vendor}\\NativeMessagingHosts\\{HOST_NAME}")
    }

    pub fn manifest_name(self) -> &'static str {
        match self {
            Self::Chrome | Self::Edge => "native-host-chromium.json",
            Self::Firefox => "native-host-firefox.json",
        }
    }

    pub fn support_directory(self) -> &'static str {
        match self {
            Self::Chrome => "Google/Chrome/NativeMessagingHosts",
            Self::Edge => "Microsoft Edge/NativeMessagingHosts",
            Self::Firefox => "Mozilla/NativeMessagingHosts",
        }
    }

    pub fn register_in(support: &Path, copies: &Path, host: &Path) -> io::Result<()> {
        if !host.is_file() {
            return Ok(());
        }
        let copy = install(host, copies)?;
        Self::ALL
            .map(|browser| browser.write_manifest(support, &copy))
            .into_iter()
            .collect()
    }

    fn write_manifest(self, support: &Path, host: &Path) -> io::Result<()> {
        let directory = support.join(self.support_directory());
        std::fs::create_dir_all(&directory)?;
        let manifest = directory.join(format!("{HOST_NAME}.json"));
        std::fs::write(manifest, self.manifest(host))
    }

    pub fn manifest(self, host: &Path) -> String {
        const EXTENSION_ORIGIN: &str = "chrome-extension://pmikcdncoklnheachgjnipahahdnjcfp/";
        const GECKO_ID: &str = "extension@animemoria";
        let (key, allowed) = match self {
            Self::Chrome | Self::Edge => ("allowed_origins", EXTENSION_ORIGIN),
            Self::Firefox => ("allowed_extensions", GECKO_ID),
        };
        let mut manifest = serde_json::json!({
            "name": HOST_NAME,
            "description": "Animemoria",
            "path": host,
            "type": "stdio",
        });
        manifest[key] = serde_json::json!([allowed]);
        manifest.to_string()
    }
}

fn install(host: &Path, copies: &Path) -> io::Result<PathBuf> {
    let name = host.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(copies)?;
    let copy = copies.join(name);
    let staged = copy.with_extension("new");
    std::fs::copy(host, &staged)?;
    std::fs::rename(&staged, &copy)?;
    Ok(copy)
}
