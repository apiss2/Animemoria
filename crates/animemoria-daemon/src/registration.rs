use std::path::Path;

pub const HOST_NAME: &str = "dev.animemoria.host";
const EXTENSION_ORIGIN: &str = "chrome-extension://pmikcdncoklnheachgjnipahahdnjcfp/";
const GECKO_ID: &str = "extension@animemoria";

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

    pub fn manifest(self, host: &Path) -> String {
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
