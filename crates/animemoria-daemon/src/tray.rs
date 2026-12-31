#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub capture: i64,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayMenu {
    pub status: String,
    pub recent: Vec<Recent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayItem {
    Recent(i64),
    Record,
    OpenFolder,
    Settings,
    Quit,
}

impl TrayItem {
    const RECENT: &str = "recent:";

    pub const RECENT_HEADING: &'static str = "最近の撮影";

    pub const COMMANDS: [(Self, &'static str); 4] = [
        (Self::Record, "録画開始・停止"),
        (Self::OpenFolder, "保存フォルダを開く"),
        (Self::Settings, "設定…"),
        (Self::Quit, "終了"),
    ];

    pub fn id(self) -> String {
        match self {
            Self::Recent(capture) => format!("{}{capture}", Self::RECENT),
            Self::Record => "record".to_owned(),
            Self::OpenFolder => "folder".to_owned(),
            Self::Settings => "settings".to_owned(),
            Self::Quit => "quit".to_owned(),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id.strip_prefix(Self::RECENT) {
            Some(capture) => capture.parse().ok().map(Self::Recent),
            None => Self::COMMANDS
                .into_iter()
                .map(|(item, _)| item)
                .find(|item| item.id() == id),
        }
    }
}
