use std::path::Path;

use animemoria_core::{Settings, SettingsError};
use animemoria_ipc::{
    BookmarkSummary, CaptureSummary, Connection, Endpoint, IpcError, Message, ResidentState, Tools,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("常駐プログラムに接続できません: {0}")]
    Connection(#[from] IpcError),
    #[error("{0}")]
    Refused(String),
    #[error("常駐プログラムの応答を解釈できません")]
    Unexpected,
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

#[derive(Debug, Clone)]
pub struct Client(Endpoint);

impl Client {
    pub fn new(endpoint: Endpoint) -> Self {
        Self(endpoint)
    }

    pub fn settings(&self) -> Result<Settings, ClientError> {
        match self.ask(&Message::GetSettings)? {
            Message::CurrentSettings { toml } => Ok(Settings::from_toml(&toml)?),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn state(&self) -> Result<ResidentState, ClientError> {
        match self.ask(&Message::GetState)? {
            Message::State(state) => Ok(state),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn update(&self, settings: &Settings) -> Result<(), ClientError> {
        let toml = settings.to_toml()?;
        match self.ask(&Message::UpdateSettings { toml })? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn captures(&self) -> Result<Vec<CaptureSummary>, ClientError> {
        match self.ask(&Message::GetCaptures)? {
            Message::Captures { captures } => Ok(captures),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn capture(&self, id: i64) -> Result<CaptureSummary, ClientError> {
        match self.ask(&Message::GetCapture { id })? {
            Message::CaptureFound { capture } => Ok(capture),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn add_capture(&self, kind: &str, path: &Path) -> Result<(), ClientError> {
        let request = Message::AddCapture {
            kind: kind.to_owned(),
            path: path.to_owned(),
        };
        match self.ask(&request)? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn tools(&self) -> Result<Tools, ClientError> {
        match self.ask(&Message::GetTools)? {
            Message::Tools(tools) => Ok(tools),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn bookmarks(&self) -> Result<Vec<BookmarkSummary>, ClientError> {
        match self.ask(&Message::GetBookmarks)? {
            Message::Bookmarks { bookmarks } => Ok(bookmarks),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn set_memo(&self, id: i64, memo: &str) -> Result<(), ClientError> {
        let memo = memo.to_owned();
        self.accepted(&Message::SetBookmarkMemo { id, memo })
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<(), ClientError> {
        self.accepted(&Message::DeleteBookmark { id })
    }

    fn accepted(&self, request: &Message) -> Result<(), ClientError> {
        match self.ask(request)? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    fn ask(&self, request: &Message) -> Result<Message, ClientError> {
        let mut connection = Connection::open(&self.0)?;
        connection.send(request)?;
        match connection.receive()? {
            Some(Message::Rejected { reason }) => Err(ClientError::Refused(reason)),
            Some(answer) => Ok(answer),
            None => Err(ClientError::Unexpected),
        }
    }
}
