use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Message, PROTOCOL_VERSION};

pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("message of {0} bytes exceeds the limit")]
    TooLarge(usize),
    #[error("stream ended inside a message")]
    Truncated,
    #[error("message is not understood")]
    Invalid(#[from] serde_json::Error),
    #[error("protocol version {0} is not supported")]
    Version(u32),
    #[error("another instance is already listening")]
    AlreadyRunning,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Serialize, Deserialize)]
struct Envelope<B> {
    version: u32,
    body: B,
}

pub fn write_message(output: &mut impl Write, message: &Message) -> Result<(), IpcError> {
    let frame = serde_json::to_vec(&Envelope {
        version: PROTOCOL_VERSION,
        body: message,
    })?;
    if frame.len() > MAX_MESSAGE_BYTES {
        return Err(IpcError::TooLarge(frame.len()));
    }
    let mut bytes = (frame.len() as u32).to_le_bytes().to_vec();
    bytes.extend(frame);
    output.write_all(&bytes)?;
    output.flush()?;
    Ok(())
}

pub fn read_message(input: &mut impl Read) -> Result<Option<Message>, IpcError> {
    let mut header = Vec::with_capacity(4);
    input.by_ref().take(4).read_to_end(&mut header)?;
    if header.is_empty() {
        return Ok(None);
    }
    let header: [u8; 4] = header.try_into().map_err(|_| IpcError::Truncated)?;
    let length = u32::from_le_bytes(header) as usize;
    if length > MAX_MESSAGE_BYTES {
        return Err(IpcError::TooLarge(length));
    }
    let mut frame = Vec::with_capacity(length);
    input.take(length as u64).read_to_end(&mut frame)?;
    if frame.len() != length {
        return Err(IpcError::Truncated);
    }
    let envelope: Envelope<serde_json::Value> = serde_json::from_slice(&frame)?;
    if envelope.version != PROTOCOL_VERSION {
        return Err(IpcError::Version(envelope.version));
    }
    Ok(Some(serde_json::from_value(envelope.body)?))
}
