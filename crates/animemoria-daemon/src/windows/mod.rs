mod core;
mod host;
mod media;
mod osd;
mod registration;
mod shell;

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;

use animemoria_daemon::{Layout, prepare, serve};

pub fn attach_console() {
    if let Err(error) = winsafe::AttachConsole(winsafe::PidParent::Parent) {
        tracing::debug!(%error, "no console to write to");
    }
}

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
    if default
        && let Some(data) = layout.history.parent()
        && let Err(error) = registration::register(&data.join("native-messaging"))
    {
        tracing::warn!(%error, "the browser connection cannot be registered");
    }
}
