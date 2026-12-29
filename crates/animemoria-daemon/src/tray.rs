const RECENT: &str = "recent:";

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
    ChooseFile,
    OpenFolder,
    Record,
    Lock,
    Settings,
    Quit,
}

impl TrayItem {
    pub const RECENT_HEADING: &'static str = "最近の撮影";

    pub const COMMANDS: [(Self, &'static str); 6] = [
        (Self::ChooseFile, "ファイルを開く…"),
        (Self::OpenFolder, "保存フォルダを開く"),
        (Self::Record, "録画開始 / 停止"),
        (Self::Lock, "対象ウィンドウのロック切替"),
        (Self::Settings, "設定…"),
        (Self::Quit, "終了"),
    ];

    pub fn id(self) -> String {
        match self {
            Self::Recent(capture) => format!("{RECENT}{capture}"),
            Self::ChooseFile => "choose".to_owned(),
            Self::OpenFolder => "folder".to_owned(),
            Self::Record => "record".to_owned(),
            Self::Lock => "lock".to_owned(),
            Self::Settings => "settings".to_owned(),
            Self::Quit => "quit".to_owned(),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id.strip_prefix(RECENT) {
            Some(capture) => capture.parse().ok().map(Self::Recent),
            None => Self::COMMANDS
                .into_iter()
                .map(|(item, _)| item)
                .find(|item| item.id() == id),
        }
    }
}
