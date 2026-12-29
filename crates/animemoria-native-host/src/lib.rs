mod relay;

use std::io::{self, Read, Write};

use thiserror::Error;

pub use relay::relay;

pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum MessageError {
    #[error("message of {0} bytes exceeds the limit")]
    TooLarge(usize),
    #[error("stream ended inside a message")]
    Truncated,
    #[error("message is not valid JSON")]
    Invalid(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn read_message(input: &mut impl Read) -> Result<Option<serde_json::Value>, MessageError> {
    let mut header = Vec::with_capacity(4);
    input.by_ref().take(4).read_to_end(&mut header)?;
    if header.is_empty() {
        return Ok(None);
    }
    let header: [u8; 4] = header.try_into().map_err(|_| MessageError::Truncated)?;
    let length = u32::from_le_bytes(header) as usize;
    if length > MAX_MESSAGE_BYTES {
        return Err(MessageError::TooLarge(length));
    }
    let mut body = Vec::with_capacity(length);
    input.take(length as u64).read_to_end(&mut body)?;
    if body.len() != length {
        return Err(MessageError::Truncated);
    }
    Ok(Some(serde_json::from_slice(&body)?))
}

pub fn write_message(
    output: &mut impl Write,
    message: &serde_json::Value,
) -> Result<(), MessageError> {
    let body = serde_json::to_vec(message)?;
    if body.len() > MAX_MESSAGE_BYTES {
        return Err(MessageError::TooLarge(body.len()));
    }
    output.write_all(&(body.len() as u32).to_le_bytes())?;
    output.write_all(&body)?;
    output.flush()?;
    Ok(())
}
