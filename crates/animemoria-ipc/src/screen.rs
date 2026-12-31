use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Settings,
    Capture(i64),
    File(PathBuf),
}

impl Screen {
    const SETTINGS: &str = "--settings";
    const EDIT: &str = "--edit";

    pub fn arguments(&self) -> Vec<OsString> {
        match self {
            Self::Settings => vec![Self::SETTINGS.into()],
            Self::Capture(id) => vec![Self::EDIT.into(), id.to_string().into()],
            Self::File(path) => vec![Self::EDIT.into(), path.into()],
        }
    }

    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Option<Self> {
        let arguments: Vec<OsString> = arguments.into_iter().collect();
        match arguments.as_slice() {
            [] => Some(Self::Settings),
            [flag] if flag == Self::SETTINGS => Some(Self::Settings),
            [flag, target] if flag == Self::EDIT => Some(
                target
                    .to_str()
                    .and_then(|text| text.parse().ok())
                    .map_or_else(|| Self::File(target.into()), Self::Capture),
            ),
            _ => None,
        }
    }
}
