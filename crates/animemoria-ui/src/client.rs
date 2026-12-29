use animemoria_core::{Settings, SettingsError};
use animemoria_ipc::{Connection, Endpoint, IpcError, Message, ResidentState};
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
