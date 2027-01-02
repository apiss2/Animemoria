use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_media::Picture;
use animemoria_ui::{Client, Document, Reservation, Source, Video, open};
use anti_webui::prelude::*;

use super::canvas::Shown;
use super::chrome::{group, stage, status, tool, top_bar};
use super::icons;
use super::pan::PanState;
use super::still;

#[derive(Clone)]
pub(super) struct Workspace {
    pub client: Client,
    pub document: Signal<Option<Document>>,
    pub tools: Signal<Option<Tools>>,
    pub source: Signal<PathBuf>,
    pub origin: Signal<Option<i64>>,
    pub opened: Signal<u64>,
    pub message: Signal<String>,
    pub cropping: Signal<bool>,
    pub pan: PanState,
    pub reservation: Reservation,
}

impl Workspace {
    fn new(client: Client, reservation: Reservation) -> Self {
        Self {
            client,
            document: signal(None),
            tools: signal(None),
            source: signal(PathBuf::new()),
            origin: signal(None),
            opened: signal(0),
            message: signal(String::new()),
            cropping: signal(false),
            pan: PanState::new(),
            reservation,
        }
    }

    fn open(&self, path: PathBuf, capture: Option<CaptureSummary>) {
        match self.load(&path, capture.as_ref()) {
            Ok(()) => self.message.set(String::new()),
            Err(error) => self.message.set(error),
        }
    }

    fn load(&self, path: &std::path::Path, capture: Option<&CaptureSummary>) -> Result<(), String> {
        let tools = self.client.tools().map_err(|e| e.to_string())?;
        let document = open(&tools, path, capture).map_err(|e| e.to_string())?;
        let replaced = self.reservation.opening(&self.client, path, bin);
        self.tools.set(Some(tools));
        self.source.set(path.to_owned());
        self.origin.set(capture.map(|capture| capture.id));
        self.document.set(Some(document));
        self.cropping.set(false);
        self.pan.clear();
        self.opened.update(|serial| *serial += 1);
        replaced.map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Preview {
    pub shown: Signal<Shown>,
    wanted: Signal<Option<Duration>>,
    busy: Signal<bool>,
}

impl Preview {
    pub fn new() -> Self {
        Self {
            shown: signal(Shown::default()),
            wanted: signal(None),
            busy: signal(false),
        }
    }
}

pub(super) fn show_picture(preview: Preview, picture: &Picture) {
    let rgba = picture
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    preview.shown.update(|shown| {
        shown.serial += 1;
        shown.size = (picture.width, picture.height);
        shown.rgba = Arc::new(rgba);
    });
}

pub(super) fn video_of(workspace: &Workspace) -> Option<(Video, Tools)> {
    match (
        workspace.document.get_untracked(),
        workspace.tools.get_untracked(),
    ) {
        (Some(Document::Video(video)), Some(tools)) => Some((video, tools)),
        _ => None,
    }
}

pub(super) fn seek(workspace: &Workspace, preview: Preview, time: Duration) {
    preview.wanted.set(Some(time));
    if !preview.busy.get_untracked() {
        extract(workspace.clone(), preview);
    }
}

fn extract(workspace: Workspace, preview: Preview) {
    let (Some(time), Some((video, tools))) = (preview.wanted.get_untracked(), video_of(&workspace))
    else {
        return;
    };
    preview.wanted.set(None);
    preview.busy.set(true);
    let done = ui_channel(move |result: Result<Picture, String>| {
        preview.busy.set(false);
        match result {
            Ok(picture) => show_picture(preview, &picture),
            Err(error) => workspace.message.set(error),
        }
        if preview.wanted.get_untracked().is_some() {
            extract(workspace.clone(), preview);
        }
    });
    thread::spawn(move || done.send(video.preview(&tools, time).map_err(|e| e.to_string())));
}

pub(super) struct Finished {
    pub message: String,
    pub close: bool,
}

impl Finished {
    pub fn open(message: &str) -> Self {
        Self {
            message: message.to_owned(),
            close: false,
        }
    }
}

pub(super) fn in_background(
    workspace: &Workspace,
    waiting: &str,
    job: impl FnOnce() -> Result<Finished, String> + Send + 'static,
) {
    let message = workspace.message;
    message.set(waiting.to_owned());
    let done = ui_channel(move |result: Result<Finished, String>| match result {
        Ok(finished) => {
            message.set(finished.message);
            if finished.close {
                leave();
            }
        }
        Err(error) => message.set(error),
    });
    thread::spawn(move || done.send(job()));
}

pub(super) fn leave() {
    const SHOWN: Duration = Duration::from_millis(1200);
    thread::spawn(|| {
        thread::sleep(SHOWN);
        quit();
    });
}

pub(super) fn source_of(workspace: &Workspace) -> Source {
    Source {
        path: workspace.source.get_untracked(),
        origin: workspace.origin.get_untracked(),
    }
}

#[cfg(target_os = "macos")]
pub fn bin(path: &Path) -> Result<(), trash::Error> {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};

    let mut context = trash::TrashContext::default();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context.delete(path)
}

#[cfg(not(target_os = "macos"))]
pub fn bin(path: &Path) -> Result<(), trash::Error> {
    trash::delete(path)
}

pub(super) fn after_saving(
    client: &Client,
    reservation: &Reservation,
    source: &Source,
    saved: &Path,
    message: &str,
) -> Result<Finished, String> {
    reservation
        .saved(client, source, saved)
        .map_err(|e| e.to_string())?;
    Ok(Finished::open(message))
}

pub(super) fn bin_button(workspace: &Workspace) -> Div {
    let workspace = workspace.clone();
    tool(
        icons::trash(),
        "元ファイルをゴミ箱へ移動",
        move || {
            let (client, source) = (workspace.client.clone(), source_of(&workspace));
            workspace.reservation.cancel();
            in_background(&workspace, "ゴミ箱へ移動中", move || {
                source.discard(&client, bin).map_err(|e| e.to_string())?;
                Ok(Finished {
                    message: "ゴミ箱へ移動しました".to_owned(),
                    close: true,
                })
            });
        },
    )
}

pub(super) fn copy(picture: &Picture) -> Result<(), String> {
    let bytes = picture
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect::<Vec<_>>();
    arboard::Clipboard::new()
        .and_then(|mut clipboard| {
            clipboard.set_image(arboard::ImageData {
                width: picture.width as usize,
                height: picture.height as usize,
                bytes: bytes.into(),
            })
        })
        .map_err(|e| e.to_string())
}

fn panel(workspace: Workspace, preview: Preview) -> Div {
    match workspace.document.get_untracked() {
        Some(Document::Still(shot)) => still::screen(workspace, preview, shot.count()),
        Some(Document::Video(video)) => super::video::screen(workspace, preview, &video),
        None => div()
            .flex()
            .flex_col()
            .size_full()
            .child(top_bar(status(workspace.message), group(), group()))
            .child(stage(div())),
    }
}

fn editor(workspace: Workspace) -> Div {
    let opened = workspace.opened;
    let (dropped, typed) = (workspace.clone(), workspace.clone());
    let preview = Preview::new();
    let keyboard = node_ref();
    effect(move || {
        if keyboard.get().is_some() {
            keyboard.focus();
        }
    });
    div()
        .focusable()
        .node_ref(keyboard)
        .relative()
        .flex_1()
        .min_h(0.0_f32)
        .w_full()
        .on_drop_files(move |paths, _| {
            if let Some(path) = paths.first() {
                dropped.open(path.clone(), None);
            }
        })
        .on_key_down(move |event| still::pressed(&typed, preview, event))
        .child(div().absolute().inset(0.0_f32).child(for_each(
            move || vec![opened.get()],
            |serial| *serial,
            move |_| panel(workspace.clone(), preview),
        )))
}

pub(super) fn file(client: Client, reservation: Reservation, path: PathBuf) -> Div {
    let workspace = Workspace::new(client, reservation);
    workspace.open(path, None);
    editor(workspace)
}

pub(super) fn capture(client: Client, reservation: Reservation, id: i64) -> Div {
    let workspace = Workspace::new(client, reservation);
    match workspace.client.capture(id) {
        Ok(capture) => workspace.open(capture.path.clone(), Some(capture)),
        Err(error) => workspace.message.set(error.to_string()),
    }
    editor(workspace)
}
