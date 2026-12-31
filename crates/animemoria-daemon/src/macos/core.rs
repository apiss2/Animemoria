use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use animemoria_capture::{MacAudio, MacDesktop, MacVideo};
use animemoria_daemon::{
    Event, Layout, MediaSession, MediaSessions, Platform, Resident, Setup, Shell, UiProcess,
    run as serve_events,
};
use animemoria_media::{VideoEncoder, detect_encoder};
use chrono::Local;

use super::banner::Notice;
use super::host::UiCommand;
use super::shell::{HostProxy, MacClipboard};

struct NoMedia;

impl MediaSessions for NoMedia {
    fn sessions(&self) -> Vec<MediaSession> {
        Vec::new()
    }
}

pub fn run(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
    inbox: &Receiver<Event>,
    commands: Sender<UiCommand>,
) {
    let last = match resident(layout, ffmpeg, events, &commands) {
        Ok(resident) => {
            serve_events(resident, inbox);
            UiCommand::Quit
        }
        Err(error) => {
            tracing::error!(%error, "resident cannot start");
            UiCommand::Fail(Notice {
                title: "Animemoria を開始できません".to_owned(),
                body: error.to_string(),
                capture: None,
            })
        }
    };
    commands.send(last).ok();
}

fn resident(
    layout: Layout,
    ffmpeg: PathBuf,
    events: Sender<Event>,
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
        shell: shell(commands)?,
        layout,
        ffmpeg,
        encoder,
        clock: Box::new(Local::now),
        events,
    })?;
    Ok(resident)
}

fn shell(commands: &Sender<UiCommand>) -> std::io::Result<Shell> {
    let proxy = HostProxy(commands.clone());
    let ui = std::env::current_exe()?.with_file_name("animemoria-ui");
    Ok(Shell {
        notifier: Arc::new(proxy.clone()),
        clipboard: Arc::new(MacClipboard),
        osd: Box::new(proxy.clone()),
        shortcuts: Box::new(proxy.clone()),
        tray: Box::new(proxy.clone()),
        files: Box::new(proxy),
        ui: Box::new(UiProcess::new(ui)),
    })
}
