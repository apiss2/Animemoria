use std::path::Path;

use animemoria_core::{Settings, SettingsError};
use animemoria_ipc::{CaptureSummary, Connection, Endpoint, IpcError, Message, Tools};
use thiserror::Error;

use crate::Form;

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

    pub fn update(&self, settings: &Settings) -> Result<(), ClientError> {
        let toml = settings.to_toml()?;
        match self.ask(&Message::UpdateSettings { toml })? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn hold_shortcuts(&self, held: bool) -> Result<(), ClientError> {
        match self.ask(&Message::HoldShortcuts { held })? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn commit(&self, form: &Form) -> Result<Option<Settings>, String> {
        let current = self.settings().map_err(|error| error.to_string())?;
        let next = form.apply(&current).map_err(|error| error.to_string())?;
        if next == current {
            return Ok(None);
        }
        self.update(&next).map_err(|error| error.to_string())?;
        Ok(Some(next))
    }

    pub fn capture(&self, id: i64) -> Result<CaptureSummary, ClientError> {
        match self.ask(&Message::GetCapture { id })? {
            Message::CaptureFound { capture } => Ok(capture),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn add_capture(
        &self,
        kind: &str,
        path: &Path,
        source: Option<i64>,
    ) -> Result<(), ClientError> {
        let request = Message::AddCapture {
            kind: kind.to_owned(),
            path: path.to_owned(),
            source,
        };
        match self.ask(&request)? {
            Message::Accepted => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    pub fn delete_capture(&self, id: i64) -> Result<(), ClientError> {
        match self.ask(&Message::DeleteCapture { id })? {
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
