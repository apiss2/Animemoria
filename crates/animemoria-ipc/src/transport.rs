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

pub struct Server {
    listener: Listener,
    #[cfg(unix)]
    _claim: std::fs::File,
}

impl Server {
    pub fn bind(endpoint: &Endpoint) -> Result<Self, IpcError> {
        platform::listen(endpoint)
    }

    pub fn accept(&self) -> Result<Connection, IpcError> {
        Ok(Connection(self.listener.accept()?))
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

    pub fn listen(endpoint: &Endpoint) -> Result<Server, IpcError> {
        let owner_only = SecurityDescriptor::deserialize(u16cstr!("D:P(A;;GA;;;OW)"))?;
        let listener = create(
            ListenerOptions::new()
                .name(name(endpoint)?)
                .security_descriptor(owner_only),
        )?;
        Ok(Server { listener })
    }
}

#[cfg(unix)]
mod platform {
    use std::fs::{File, Permissions, TryLockError};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    use interprocess::local_socket::GenericFilePath;

    use super::*;

    fn path(endpoint: &Endpoint) -> PathBuf {
        std::env::temp_dir().join(format!("{}.sock", endpoint.0))
    }

    pub fn name(endpoint: &Endpoint) -> io::Result<Name<'static>> {
        path(endpoint).to_fs_name::<GenericFilePath>()
    }

    fn claim(endpoint: &Endpoint) -> Result<File, IpcError> {
        let claim = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path(endpoint).with_extension("lock"))?;
        match claim.try_lock() {
            Ok(()) => Ok(claim),
            Err(TryLockError::WouldBlock) => Err(IpcError::AlreadyRunning),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    fn clear(path: &Path) -> io::Result<()> {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    fn open(endpoint: &Endpoint, path: &Path) -> Result<Listener, IpcError> {
        let listener = create(ListenerOptions::new().name(name(endpoint)?))?;
        std::fs::set_permissions(path, Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    pub fn listen(endpoint: &Endpoint) -> Result<Server, IpcError> {
        let claim = claim(endpoint)?;
        let path = path(endpoint);
        clear(&path)?;
        Ok(Server {
            listener: open(endpoint, &path)?,
            _claim: claim,
        })
    }
}
