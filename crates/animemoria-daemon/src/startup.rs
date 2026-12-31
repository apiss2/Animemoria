use std::error::Error;
use std::path::{Path, PathBuf};

use animemoria_ipc::{Endpoint, IpcError, Server};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

use crate::{Layout, resolve_ffmpeg, show_running_instance};

const APPLICATION: &str = "Animemoria";
const KEPT_LOGS: usize = 7;

pub struct Startup {
    pub layout: Layout,
    pub ffmpeg: PathBuf,
    pub server: Server,
    pub log: WorkerGuard,
}

pub fn prepare(home: Option<&Path>) -> Result<Option<Startup>, Box<dyn Error>> {
    let Some(server) = claim(&Endpoint::for_current_user())? else {
        return Ok(None);
    };
    let layout = layout(home)?;
    layout.create()?;
    let log = logging(&layout)?;
    Ok(Some(Startup {
        ffmpeg: ffmpeg()?,
        layout,
        server,
        log,
    }))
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
    Ok(resolve_ffmpeg(
        directory,
        &executable,
        configured,
        Path::is_file,
    ))
}

fn layout(home: Option<&Path>) -> Result<Layout, &'static str> {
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
