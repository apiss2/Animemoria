use std::ffi::OsString;
use std::path::PathBuf;

const SETTINGS: &str = "--settings";
const EDIT: &str = "--edit";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Settings,
    Capture(i64),
    File(PathBuf),
}

impl Screen {
    pub fn arguments(&self) -> Vec<OsString> {
        match self {
            Self::Settings => vec![SETTINGS.into()],
            Self::Capture(id) => vec![EDIT.into(), id.to_string().into()],
            Self::File(path) => vec![EDIT.into(), path.into()],
        }
    }

    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Option<Self> {
        let arguments: Vec<OsString> = arguments.into_iter().collect();
        match arguments.as_slice() {
            [] => Some(Self::Settings),
            [flag] if flag == SETTINGS => Some(Self::Settings),
            [flag, target] if flag == EDIT => Some(
                target
                    .to_str()
                    .and_then(|text| text.parse().ok())
                    .map_or_else(|| Self::File(target.into()), Self::Capture),
            ),
            _ => None,
        }
    }
}
