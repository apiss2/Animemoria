mod framing;
mod message;
mod transport;

pub use framing::{IpcError, MAX_MESSAGE_BYTES, read_message, write_message};
pub use message::{Message, PROTOCOL_VERSION, PlaybackReport, ResidentState, VideoBox};
pub use transport::{Connection, Endpoint, Server};
