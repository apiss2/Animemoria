mod framing;
mod message;
mod screen;
mod transport;

pub use framing::{IpcError, MAX_MESSAGE_BYTES, read_message, write_message};
pub use message::{
    CaptureSummary, Message, PROTOCOL_VERSION, PlaybackReport, ResidentState, Tools, VideoBox,
};
pub use screen::Screen;
pub use transport::{Connection, Endpoint, Server};
