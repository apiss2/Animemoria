use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use animemoria_capture::{MacAudio, MacDesktop, MacVideo};
use animemoria_daemon::{
    Event, Layout, Notifier, Platform, Resident, Setup, Shell, UiProcess, run as serve_events,
};
use animemoria_media::{VideoEncoder, detect_encoder};
use chrono::Local;

use super::host::UiCommand;
use super::media::NoMedia;
use super::shell::{HostProxy, MacClipboard, ScriptNotifier};

pub fn run(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
    inbox: &Receiver<Event>,
    commands: Sender<UiCommand>,
) {
    let notifier = Arc::new(ScriptNotifier);
    match resident(layout, ffmpeg, events, notifier.clone(), &commands) {
        Ok(resident) => serve_events(resident, inbox),
        Err(error) => {
            tracing::error!(%error, "resident cannot start");
            notifier.notify("Animemoria を開始できません", &error.to_string());
        }
    }
    commands.send(UiCommand::Quit).ok();
}

fn resident(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
    notifier: Arc<ScriptNotifier>,
    commands: &Sender<UiCommand>,
) -> Result<Resident, Box<dyn std::error::Error>> {
    let encoder = detect_encoder(&ffmpeg, VideoEncoder::MACOS)?;
    tracing::info!(encoder = encoder.name(), ffmpeg = %ffmpeg.display(), "encoder chosen");
    let resident = Resident::new(Setup {
        platform: Platform {
            desktop: Box::new(MacDesktop::new()?),
            video: Box::new(MacVideo),
            audio: Box::new(MacAudio),
            media: Box::new(NoMedia),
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

fn shell(notifier: Arc<ScriptNotifier>, commands: &Sender<UiCommand>) -> std::io::Result<Shell> {
    let proxy = HostProxy(commands.clone());
    let ui = std::env::current_exe()?.with_file_name("animemoria-ui");
    Ok(Shell {
        notifier,
        clipboard: Arc::new(MacClipboard),
        osd: Box::new(proxy.clone()),
        shortcuts: Box::new(proxy.clone()),
        tray: Box::new(proxy.clone()),
        files: Box::new(proxy),
        ui: Box::new(UiProcess::new(ui)),
    })
}
