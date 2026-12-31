use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use animemoria_capture::{WindowsAudio, WindowsDesktop, WindowsVideo};
use animemoria_daemon::{
    Event, Layout, Notifier, Platform, Resident, Setup, Shell, UiProcess, run as serve_events,
};
use animemoria_media::{VideoEncoder, detect_encoder};
use chrono::Local;

use super::files::WindowsFiles;
use super::host::UiCommand;
use super::media::SystemMedia;
use super::shell::{HostProxy, ToastNotifier, WindowsClipboard};

pub fn run(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
    inbox: &Receiver<Event>,
    commands: Sender<UiCommand>,
) {
    let notifier = Arc::new(ToastNotifier::register(events.clone()));
    match resident(layout, ffmpeg, events, notifier.clone(), &commands) {
        Ok(resident) => serve_events(resident, inbox),
        Err(error) => {
            tracing::error!(%error, "resident cannot start");
            notifier.notify("Animemoria を開始できません", &error.to_string(), None);
        }
    }
    commands.send(UiCommand::Quit).ok();
}

fn resident(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
    notifier: Arc<ToastNotifier>,
    commands: &Sender<UiCommand>,
) -> Result<Resident, Box<dyn std::error::Error>> {
    let encoder = detect_encoder(&ffmpeg, VideoEncoder::WINDOWS)?;
    tracing::info!(encoder = encoder.name(), ffmpeg = %ffmpeg.display(), "encoder chosen");
    let resident = Resident::new(Setup {
        platform: Platform {
            desktop: Box::new(WindowsDesktop::new()?),
            video: Box::new(WindowsVideo),
            audio: Box::new(WindowsAudio),
            media: Box::new(SystemMedia),
        },
        shell: shell(notifier, commands)?,
        layout,
        ffmpeg,
        encoder,
        clock: Box::new(Local::now),
        events,
    })?;
    Ok(resident)
}

fn shell(notifier: Arc<ToastNotifier>, commands: &Sender<UiCommand>) -> std::io::Result<Shell> {
    let proxy = HostProxy(commands.clone());
    let ui = std::env::current_exe()?.with_file_name("animemoria-ui.exe");
    Ok(Shell {
        notifier,
        clipboard: Arc::new(WindowsClipboard),
        osd: Box::new(proxy.clone()),
        shortcuts: Box::new(proxy.clone()),
        tray: Box::new(proxy),
        files: Box::new(WindowsFiles),
        ui: Box::new(UiProcess::new(ui)),
    })
}
