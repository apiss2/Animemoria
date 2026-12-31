use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use animemoria_ipc::{Endpoint, IpcError, Server};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

use crate::paths::{ffmpeg_directories, resolve_ffmpeg};
use crate::server::show_running_instance;
use crate::{Layout, Telemetry};

pub struct Startup {
    pub layout: Layout,
    pub ffmpeg: PathBuf,
    pub server: Server,
    pub log: WorkerGuard,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidArguments;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Resident { home: Option<PathBuf> },
    DeleteTelemetry { home: Option<PathBuf> },
}

pub fn command(arguments: impl IntoIterator<Item = OsString>) -> Result<Command, InvalidArguments> {
    let mut arguments = arguments.into_iter();
    let (mut home, mut delete) = (None, false);
    while let Some(argument) = arguments.next() {
        if argument == "--home" && home.is_none() {
            home = Some(arguments.next().ok_or(InvalidArguments)?.into());
        } else if argument == "--delete-telemetry" && !delete {
            delete = true;
        } else {
            return Err(InvalidArguments);
        }
    }
    Ok(if delete {
        Command::DeleteTelemetry { home }
    } else {
        Command::Resident { home }
    })
}

pub fn delete_telemetry(home: Option<&Path>) -> Result<(), Box<dyn Error>> {
    Telemetry::built(layout(home)?).delete()?;
    Ok(())
}

pub fn prepare(home: Option<&Path>) -> Result<Option<Startup>, Box<dyn Error>> {
    claim(&Endpoint::for_current_user())?
        .map(|server| open(server, home))
        .transpose()
}

fn open(server: Server, home: Option<&Path>) -> Result<Startup, Box<dyn Error>> {
    let layout = layout(home)?;
    layout.create()?;
    let log = logging(&layout)?;
    Ok(Startup {
        ffmpeg: ffmpeg()?,
        layout,
        server,
        log,
    })
}

fn claim(endpoint: &Endpoint) -> Result<Option<Server>, IpcError> {
    match Server::bind(endpoint) {
        Ok(server) => Ok(Some(server)),
        Err(IpcError::AlreadyRunning) => show_running_instance(endpoint).map(|()| None),
        Err(error) => Err(error),
    }
}

fn ffmpeg() -> Result<PathBuf, Box<dyn Error>> {
    let program = std::env::current_exe()?;
    let directory = program.parent().ok_or("program has no directory")?;
    let executable = format!("ffmpeg{}", std::env::consts::EXE_SUFFIX);
    let configured = std::env::var_os("ANIMEMORIA_FFMPEG").map(PathBuf::from);
    let searched = if cfg!(target_os = "macos") {
        ffmpeg_directories(std::env::var_os("PATH").as_deref())
    } else {
        Vec::new()
    };
    Ok(resolve_ffmpeg(
        directory,
        &executable,
        configured,
        &searched,
        Path::is_file,
    ))
}

fn layout(home: Option<&Path>) -> Result<Layout, &'static str> {
    const APPLICATION: &str = "Animemoria";
    if let Some(home) = home {
        let at = |name| home.join(name);
        return Ok(Layout::new(&at("config"), &at("data"), &at("pictures")));
    }
    let config = dirs::config_dir().ok_or("no configuration directory")?;
    let data = dirs::data_local_dir().ok_or("no data directory")?;
    let pictures = dirs::picture_dir().ok_or("no pictures directory")?;
    Ok(Layout::new(
        &config.join(APPLICATION),
        &data.join(APPLICATION),
        &pictures,
    ))
}

fn logging(layout: &Layout) -> Result<WorkerGuard, Box<dyn Error>> {
    const KEPT_LOGS: usize = 7;
    let files = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("daemon")
        .filename_suffix("log")
        .max_log_files(KEPT_LOGS)
        .build(&layout.logs)?;
    let (writer, guard) = tracing_appender::non_blocking(files);
    tracing_subscriber::fmt()
        .json()
        .with_writer(writer)
        .try_init()
        .map_err(|error| error.to_string())?;
    Ok(guard)
}
