use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_media::Picture;
use animemoria_ui::{Client, Crop, CropDrag, Document, Shape, Still, Video, open, output_path};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::chrome::{
    choice, group, main_tool, rule, selectable, separator, stage, status, strip, tool, top_bar,
};
use super::icons;
use super::pan::PanState;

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

fn drag(crop: Crop, held: Signal<Option<CropDrag>>, event: &GrabEvent, change: impl FnOnce(Crop)) {
    let area = (f64::from(event.rect.width), f64::from(event.rect.height));
    let at = (f64::from(event.local.x), f64::from(event.local.y));
    if event.phase == GrabPhase::Start {
        held.set(Some(CropDrag::begin(crop, area, at)));
    }
    if let Some(dragged) = held.get_untracked() {
        change(dragged.to(at));
    }
}

pub(super) fn picture_area(workspace: Workspace, preview: Preview) -> Div {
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
            let inset = if cropping.get() { 16.0_f32 } else { 0.0 };
            style.top(inset).bottom(inset).left(inset).right(inset)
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
    let button = selectable(
        icons::crop(),
        move || cropping.get(),
        move || {
            cropping.update(|on| *on = !*on);
            opening();
        },
    );
    tooltip(button, "切り抜き")
}

fn shapes(workspace: &Workspace) -> Div {
    let choices = [
        (Shape::Free, "自由"),
        (Shape::Full, "全体"),
        (Shape::Wide, "16:9"),
        (Shape::Standard, "4:3"),
    ];
    let row = choices.into_iter().fold(group(), |row, (shape, label)| {
        let workspace = workspace.clone();
        row.child(choice(label, move || {
            change_crop(&workspace, |crop| crop.shape(shape));
        }))
    });
    let document = workspace.document;
    let workspace = workspace.clone();
    let locked = move || document.get().as_ref().is_some_and(|d| crop_of(d).locked());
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
    row.child(selectable(
        div().px(10.0_f32).child(text("比率を固定")),
        locked,
        move || {
            let next = !document
                .get_untracked()
                .is_some_and(|d| crop_of(&d).locked());
            change_crop(&workspace, |crop| crop.lock(next));
        },
    ))
    .child(separator())
    .child(text(size))
}

pub(super) fn crop_bar(workspace: &Workspace) -> Div {
    let cropping = workspace.cropping;
    let workspace = workspace.clone();
    div().flex_none().w_full().child(show(
        move || cropping.get(),
        move || {
            div()
                .flex()
                .flex_col()
                .w_full()
                .child(strip(39.0).justify_center().child(shapes(&workspace)))
                .child(rule())
        },
    ))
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
    let (back, forward) = (workspace.clone(), workspace);
    group()
        .child(tool(icons::previous(), "前のコマ", move || {
            step(&back, preview, -1);
        }))
        .child(text(move || match document.get() {
            Some(Document::Still(still)) => {
                format!("{} / {}", still.index() + 1, still.count())
            }
            _ => String::new(),
        }))
        .child(tool(icons::next(), "次のコマ", move || {
            step(&forward, preview, 1);
        }))
        .child(separator())
}

fn still_screen(workspace: Workspace, preview: Preview, count: usize) -> Div {
    show_still(&workspace, preview);
    let (saving, copying) = (workspace.clone(), workspace.clone());
    let actions = group()
        .child(main_tool(icons::save(), "保存", move || {
            save_still(&saving, false);
        }))
        .child(tool(icons::copy(), "コピー", move || {
            save_still(&copying, true);
        }));
    let crop = crop_button(&workspace, || {});
    let middle = if count > 1 {
        group()
            .child(frames(workspace.clone(), preview))
            .child(crop)
    } else {
        group().child(crop)
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(top_bar(status(workspace.message), middle, actions))
        .child(crop_bar(&workspace))
        .child(stage(picture_area(workspace, preview)))
}

fn panel(workspace: Workspace, preview: Preview) -> Div {
    match workspace.document.get_untracked() {
        Some(Document::Still(still)) => still_screen(workspace, preview, still.count()),
        Some(Document::Video(video)) => super::video::screen(workspace, preview, &video),
        None => div()
            .flex()
            .flex_col()
            .size_full()
            .child(top_bar(status(workspace.message), group(), group()))
            .child(stage(div())),
    }
}

fn pressed(workspace: &Workspace, preview: Preview, event: &KeyboardEvent) {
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
        .on_key_down(move |event| pressed(&typed, preview, event))
        .child(div().absolute().inset(0.0_f32).child(for_each(
            move || vec![opened.get()],
            |serial| *serial,
            move |_| panel(workspace.clone(), preview),
        )))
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
