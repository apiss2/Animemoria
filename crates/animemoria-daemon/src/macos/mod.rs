mod banner;
mod core;
mod host;
mod osd;
mod shell;

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;

use animemoria_daemon::{Browser, Layout, prepare, serve};

pub fn attach_console() {}

pub fn start(home: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let Some(startup) = prepare(home.as_deref())? else {
        return Ok(());
    };
    register_if_default(home.is_none(), &startup.layout);
    let (events, inbox) = channel();
    let (commands, orders) = channel();
    serve(startup.server, events.clone());
    let worker = {
        let events = events.clone();
        let (layout, ffmpeg) = (startup.layout, startup.ffmpeg);
        thread::spawn(move || core::run(layout, ffmpeg, events, &inbox, commands))
    };
    host::run(events, orders)?;
    drop(startup.log);
    worker.join().map_err(|_| "resident core panicked".into())
}

fn register_if_default(default: bool, layout: &Layout) {
    if default && let Err(error) = register(layout) {
        tracing::warn!(%error, "the browser connection cannot be registered");
    }
}

fn register(layout: &Layout) -> Result<(), Box<dyn Error>> {
    let support = dirs::config_dir().ok_or("no application support directory")?;
    let data = layout.history.parent().ok_or("no data directory")?;
    let host = std::env::current_exe()?.with_file_name("animemoria-native-host");
    Browser::register_in(&support, &data.join("native-messaging"), &host)?;
    Ok(())
}
