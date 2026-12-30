use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_media::Picture;
use animemoria_ui::{Client, Crop, CropDrag, Document, Shape, Still, Video, open, output_path};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::pan::PanState;
use super::{anchored, floating, layer, line, toggle, toolbar};

#[derive(Clone)]
pub(super) struct Workspace {
    pub client: Client,
    pub document: Signal<Option<Document>>,
    pub tools: Signal<Option<Tools>>,
    pub source: Signal<PathBuf>,
    pub opened: Signal<u64>,
    pub message: Signal<String>,
    pub cropping: Signal<bool>,
    pub pan: PanState,
    pub keyboard: NodeRef,
}

impl Workspace {
    fn new(client: Client) -> Self {
        Self {
            client,
            document: signal(None),
            tools: signal(None),
            source: signal(PathBuf::new()),
            opened: signal(0),
            message: signal(String::new()),
            cropping: signal(false),
            pan: PanState::new(),
            keyboard: node_ref(),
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
        self.tools.set(Some(tools));
        self.source.set(path.to_owned());
        self.document.set(Some(document));
        self.cropping.set(false);
        self.pan.clear();
        self.opened.update(|serial| *serial += 1);
        Ok(())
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

fn crop_of(document: &Document) -> Crop {
    match document {
        Document::Still(still) => still.crop,
        Document::Video(video) => video.crop,
    }
}

fn change_crop(workspace: &Workspace, change: impl FnOnce(&mut Crop)) {
    workspace.document.update(|document| match document {
        Some(Document::Still(still)) => change(&mut still.crop),
        Some(Document::Video(video)) => change(&mut video.crop),
        None => {}
    });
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

fn still_of(workspace: &Workspace) -> Option<Still> {
    match workspace.document.get_untracked() {
        Some(Document::Still(still)) => Some(still),
        _ => None,
    }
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

fn show_still(workspace: &Workspace, preview: Preview) {
    let Some(still) = still_of(workspace) else {
        return;
    };
    match still.picture() {
        Ok(picture) => show_picture(preview, &picture),
        Err(error) => workspace.message.set(error.to_string()),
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

pub(super) fn in_background(
    workspace: &Workspace,
    waiting: &str,
    job: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    let message = workspace.message;
    message.set(waiting.to_owned());
    let done = ui_channel(move |result: Result<String, String>| {
        message.set(result.unwrap_or_else(|error| error));
    });
    thread::spawn(move || done.send(job()));
}

pub(super) fn drag(
    crop: Crop,
    held: Signal<Option<CropDrag>>,
    event: &GrabEvent,
    change: impl FnOnce(Crop),
) {
    let area = (f64::from(event.rect.width), f64::from(event.rect.height));
    let at = (f64::from(event.local.x), f64::from(event.local.y));
    if event.phase == GrabPhase::Start {
        held.set(Some(CropDrag::begin(crop, area, at)));
    }
    if let Some(dragged) = held.get_untracked() {
        change(dragged.to(at));
    }
}

fn picture_area(workspace: Workspace, preview: Preview) -> Div {
    let held = signal(None);
    let (document, cropping) = (workspace.document, workspace.cropping);
    let props = move || {
        let mut shown = preview.shown.get();
        shown.crop = document
            .get()
            .as_ref()
            .map(crop_of)
            .map_or([0.0; 4], |crop| {
                let ratios = crop.ratios();
                let [x, y, width, height] =
                    [ratios.x, ratios.y, ratios.width, ratios.height].map(|v| v as f32);
                if cropping.get() {
                    [x, y, width, height]
                } else {
                    [x, y, -width, -height]
                }
            });
        shown
    };
    div()
        .absolute()
        .dyn_style(move |style| {
            let (top, rest) = if cropping.get() {
                (112.0_f32, 16.0_f32)
            } else {
                (0.0, 0.0)
            };
            style.top(top).bottom(rest).left(rest).right(rest)
        })
        .child(
            canvas(props)
                .size_full()
                .grab_threshold(0.0)
                .on_grab(move |event| {
                    let Some(document) = workspace.document.get_untracked() else {
                        return;
                    };
                    if !workspace.cropping.get_untracked() {
                        return;
                    }
                    drag(crop_of(&document), held, event, |next| {
                        change_crop(&workspace, |crop| *crop = next);
                    });
                }),
        )
}

pub(super) fn crop_button(workspace: &Workspace, opening: impl Fn() + Clone + 'static) -> Div {
    let cropping = workspace.cropping;
    toggle(
        "「」",
        move || cropping.get(),
        move || {
            cropping.update(|on| *on = !*on);
            opening();
        },
    )
}

fn shapes(workspace: &Workspace) -> Div {
    let choices = [
        (Shape::Free, "自由"),
        (Shape::Full, "全体"),
        (Shape::Wide, "16:9"),
        (Shape::Standard, "4:3"),
    ];
    let row = choices.into_iter().fold(toolbar(), |row, (shape, label)| {
        let workspace = workspace.clone();
        row.child(
            button(label).on_click(move |_| change_crop(&workspace, |crop| crop.shape(shape))),
        )
    });
    let document = workspace.document;
    let workspace = workspace.clone();
    let locked = move || document.get().as_ref().is_some_and(|d| crop_of(d).locked());
    let label = move || {
        if locked() {
            "比率固定中"
        } else {
            "比率を固定"
        }
    };
    let size = move || {
        document
            .get()
            .as_ref()
            .map(crop_of)
            .map_or_else(String::new, |crop| {
                let rect = crop.rect();
                format!("{}×{}", rect.width, rect.height)
            })
    };
    row.child(button(label).on_click(move |_| {
        let next = !locked();
        change_crop(&workspace, |crop| crop.lock(next));
    }))
    .child(text(size))
}

pub(super) fn crop_bar(workspace: &Workspace) -> Div {
    let cropping = workspace.cropping;
    let workspace = workspace.clone();
    anchored()
        .top(64.0_f32)
        .right(12.0_f32)
        .child(show(move || cropping.get(), move || shapes(&workspace)))
}

fn step(workspace: &Workspace, preview: Preview, by: isize) {
    workspace.document.update(|document| {
        if let Some(Document::Still(still)) = document {
            still.step(by);
        }
    });
    show_still(workspace, preview);
}

fn save_still(workspace: &Workspace, copy_only: bool) {
    let Some(still) = still_of(workspace) else {
        return;
    };
    let client = workspace.client.clone();
    let name = output_path(&workspace.source.get_untracked(), "png");
    let waiting = if copy_only {
        "コピー中"
    } else {
        "保存中"
    };
    in_background(workspace, waiting, move || {
        let picture = if copy_only {
            still.cropped()
        } else {
            still.save(&name)
        }
        .map_err(|e| e.to_string())?;
        copy(&picture)?;
        if copy_only {
            return Ok("コピーしました".to_owned());
        }
        client
            .add_capture("screenshot", &name)
            .map_err(|e| e.to_string())?;
        Ok("保存しました".to_owned())
    });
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

fn frames(workspace: Workspace, preview: Preview) -> Div {
    let document = workspace.document;
    let cropping = workspace.cropping;
    anchored()
        .left(0.0_f32)
        .right(0.0_f32)
        .bottom(12.0_f32)
        .justify_center()
        .child(show(
            move || !cropping.get(),
            move || {
                let (back, forward) = (workspace.clone(), workspace.clone());
                toolbar()
                    .child(button("◀").on_click(move |_| step(&back, preview, -1)))
                    .child(text(move || match document.get() {
                        Some(Document::Still(still)) => format!(
                            "{} / {}  {:+.2} 秒",
                            still.index() + 1,
                            still.count(),
                            still.offset_seconds()
                        ),
                        _ => String::new(),
                    }))
                    .child(button("▶").on_click(move |_| step(&forward, preview, 1)))
            },
        ))
}

fn still_overlays(workspace: Workspace, preview: Preview, count: usize) -> Div {
    show_still(&workspace, preview);
    let (saving, copying) = (workspace.clone(), workspace.clone());
    let bar = toolbar()
        .child(crop_button(&workspace, || {}))
        .child(button("コピー").on_click(move |_| save_still(&copying, true)))
        .child(primary_button("保存").on_click(move |_| save_still(&saving, false)));
    let shown = layer()
        .child(anchored().top(12.0_f32).right(12.0_f32).child(bar))
        .child(crop_bar(&workspace));
    if count > 1 {
        shown.child(frames(workspace, preview))
    } else {
        shown
    }
}

fn panel(workspace: Workspace, preview: Preview) -> Div {
    let Some(document) = workspace.document.get_untracked() else {
        return div();
    };
    let shown = div()
        .size_full()
        .relative()
        .child(picture_area(workspace.clone(), preview));
    match &document {
        Document::Still(still) => shown.child(still_overlays(workspace, preview, still.count())),
        Document::Video(video) => shown.child(super::video::overlays(workspace, preview, video)),
    }
}

fn status(workspace: &Workspace) -> Div {
    let (message, panning) = (workspace.message, workspace.pan.active);
    anchored()
        .left(12.0_f32)
        .dyn_style(move |style| style.top(if panning.get() { 64.0_f32 } else { 12.0 }))
        .child(show(
            move || !message.get().is_empty(),
            move || floating().child(line().child(text(move || message.get()))),
        ))
}

fn pressed(workspace: &Workspace, preview: Preview, event: &KeyboardEvent) {
    if workspace.pan.active.get_untracked() {
        super::pan::arrow(workspace, event);
        return;
    }
    let by = match event.key {
        Key::Named(NamedKey::ArrowLeft) => -1,
        Key::Named(NamedKey::ArrowRight) => 1,
        _ => return,
    };
    if still_of(workspace).is_some() {
        step(workspace, preview, by);
    }
}

fn editor(workspace: Workspace) -> Div {
    let opened = workspace.opened;
    let (dropped, typed) = (workspace.clone(), workspace.clone());
    let preview = Preview::new();
    let keyboard = workspace.keyboard;
    effect(move || {
        if keyboard.get().is_some() {
            keyboard.focus();
        }
    });
    let notice = status(&workspace);
    div()
        .focusable()
        .node_ref(keyboard)
        .relative()
        .size_full()
        .bg(rgb(0x0010_1014))
        .on_drop_files(move |paths, _| {
            if let Some(path) = paths.first() {
                dropped.open(path.clone(), None);
            }
        })
        .on_key_down(move |event| pressed(&typed, preview, event))
        .child(div().absolute().inset(0.0_f32).child(for_each(
            move || vec![opened.get()],
            |serial| *serial,
            move |_| panel(workspace.clone(), preview),
        )))
        .child(notice)
}

pub(super) fn file(client: Client, path: PathBuf) -> Div {
    let workspace = Workspace::new(client);
    workspace.open(path, None);
    editor(workspace)
}

pub(super) fn capture(client: Client, id: i64) -> Div {
    let workspace = Workspace::new(client);
    match workspace.client.capture(id) {
        Ok(capture) => workspace.open(capture.path.clone(), Some(capture)),
        Err(error) => workspace.message.set(error.to_string()),
    }
    editor(workspace)
}
