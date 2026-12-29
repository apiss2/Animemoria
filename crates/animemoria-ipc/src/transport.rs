use std::io;

use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{Listener, ListenerOptions, Name, Stream};

use crate::{IpcError, Message, read_message, write_message};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint(String);

impl Endpoint {
    pub fn new(name: &str) -> Self {
        Self(name.to_owned())
    }

    pub fn for_current_user() -> Self {
        let user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        Self(format!("animemoria-{user}"))
    }
}

pub struct Server(Listener);

impl Server {
    pub fn bind(endpoint: &Endpoint) -> Result<Self, IpcError> {
        platform::listen(endpoint).map(Self)
    }

    pub fn accept(&self) -> Result<Connection, IpcError> {
        Ok(Connection(self.0.accept()?))
    }
}

pub struct Connection(Stream);

impl Connection {
    pub fn open(endpoint: &Endpoint) -> Result<Self, IpcError> {
        Ok(Self(Stream::connect(platform::name(endpoint)?)?))
    }

    pub fn send(&mut self, message: &Message) -> Result<(), IpcError> {
        write_message(&mut self.0, message)
    }

    pub fn receive(&mut self) -> Result<Option<Message>, IpcError> {
        read_message(&mut self.0)
    }
}

fn create(options: ListenerOptions<'_>) -> Result<Listener, IpcError> {
    options.create_sync().map_err(|error| match error.kind() {
        io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied => IpcError::AlreadyRunning,
        _ => error.into(),
    })
}

#[cfg(windows)]
mod platform {
    use interprocess::local_socket::GenericNamespaced;
    use interprocess::os::windows::local_socket::ListenerOptionsExt;
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use widestring::u16cstr;

    use super::*;

    pub fn name(endpoint: &Endpoint) -> io::Result<Name<'_>> {
        endpoint.0.as_str().to_ns_name::<GenericNamespaced>()
    }

    pub fn listen(endpoint: &Endpoint) -> Result<Listener, IpcError> {
        let owner_only = SecurityDescriptor::deserialize(u16cstr!("D:P(A;;GA;;;OW)"))?;
        create(
            ListenerOptions::new()
                .name(name(endpoint)?)
                .security_descriptor(owner_only),
        )
    }
}

#[cfg(unix)]
mod platform {
    use std::path::PathBuf;

    use interprocess::local_socket::GenericFilePath;
    use interprocess::os::unix::local_socket::ListenerOptionsExt;

    use super::*;

    fn path(endpoint: &Endpoint) -> PathBuf {
        std::env::temp_dir().join(format!("{}.sock", endpoint.0))
    }

    pub fn name(endpoint: &Endpoint) -> io::Result<Name<'static>> {
        path(endpoint).to_fs_name::<GenericFilePath>()
    }

    fn remove_stale(endpoint: &Endpoint) -> Result<(), IpcError> {
        let path = path(endpoint);
        if path.exists() && Stream::connect(name(endpoint)?).is_err() {
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    pub fn listen(endpoint: &Endpoint) -> Result<Listener, IpcError> {
        remove_stale(endpoint)?;
        create(ListenerOptions::new().name(name(endpoint)?).mode(0o600))
    }
}
