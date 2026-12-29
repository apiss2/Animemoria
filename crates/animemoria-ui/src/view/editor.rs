use std::sync::Arc;
use std::thread;
use std::time::Duration;

use animemoria_gif::Looping;
use animemoria_ipc::Tools;
use animemoria_media::Picture;
use animemoria_ui::{Crop, Document, Fit, GifChoice, Grip, Shape, Still, Video, output_path};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::{Workspace, line, page, section};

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

fn in_background(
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
    held: Signal<Option<(Grip, Crop)>>,
    event: &GrabEvent,
    change: impl FnOnce(Crop),
) {
    let size = (f64::from(event.rect.width), f64::from(event.rect.height));
    let fit = Fit::new(crop.bounds(), size);
    let start = fit.source((
        f64::from(event.local.x - event.total.x),
        f64::from(event.local.y - event.total.y),
    ));
    if event.phase == GrabPhase::Start {
        held.set(Some((crop.grip(start, 16.0 / fit.scale), crop)));
    }
    if let Some((grip, from)) = held.get_untracked() {
        let moved = (
            f64::from(event.total.x) / fit.scale,
            f64::from(event.total.y) / fit.scale,
        );
        change(from.dragged(grip, moved));
    }
}

pub(super) fn picture_area(workspace: Workspace, preview: Preview) -> Div {
    let held = signal(None);
    let document = workspace.document;
    let props = move || {
        let mut shown = preview.shown.get();
        if let Some(crop) = document.get().as_ref().map(crop_of) {
            let ratios = crop.ratios();
            shown.crop = [ratios.x, ratios.y, ratios.width, ratios.height].map(|v| v as f32);
        }
        shown
    };
    div()
        .w_full()
        .child(canvas(props).w_full().h(430.0).on_grab(move |event| {
            let Some(document) = workspace.document.get_untracked() else {
                return;
            };
            drag(crop_of(&document), held, event, |next| {
                change_crop(&workspace, |crop| *crop = next);
            });
        }))
        .child(text(move || {
            document
                .get()
                .as_ref()
                .map(crop_of)
                .map_or_else(String::new, |crop| {
                    let rect = crop.rect();
                    format!(
                        "切り出し {}×{}（枠はドラッグで調整）",
                        rect.width, rect.height
                    )
                })
        }))
}

pub(super) fn shapes(workspace: &Workspace) -> Div {
    let choices = [
        (Shape::Free, "自由"),
        (Shape::Full, "全体"),
        (Shape::Wide, "16:9"),
        (Shape::Standard, "4:3"),
    ];
    let row = choices.into_iter().fold(line(), |row, (shape, label)| {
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
    row.child(button(label).on_click(move |_| {
        let next = !locked();
        change_crop(&workspace, |crop| crop.lock(next));
    }))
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
    let (Some(still), Some(tools)) = (still_of(workspace), workspace.tools.get_untracked()) else {
        return;
    };
    let client = workspace.client.clone();
    let source = workspace.source.get_untracked();
    let name = output_path(&tools.save_root, &source, "png");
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
            return Ok("クリップボードへコピーしました".to_owned());
        }
        client
            .add_capture("screenshot", &name)
            .map_err(|e| e.to_string())?;
        Ok(format!("保存してコピーしました: {}", name.display()))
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

fn still_controls(workspace: Workspace, preview: Preview) -> Div {
    show_still(&workspace, preview);
    let document = workspace.document;
    let (back, forward, saving, copying) = (
        workspace.clone(),
        workspace.clone(),
        workspace.clone(),
        workspace.clone(),
    );
    section("静止画")
        .child(
            line()
                .child(button("◀ 前のコマ").on_click(move |_| step(&back, preview, -1)))
                .child(button("次のコマ ▶").on_click(move |_| step(&forward, preview, 1)))
                .child(text(move || match document.get() {
                    Some(Document::Still(still)) => format!(
                        "{} / {}（{:+.2} 秒）",
                        still.index() + 1,
                        still.count(),
                        still.offset_seconds()
                    ),
                    _ => String::new(),
                })),
        )
        .child(shapes(&workspace))
        .child(
            line()
                .child(primary_button("別名で保存").on_click(move |_| save_still(&saving, false)))
                .child(button("コピー").on_click(move |_| save_still(&copying, true))),
        )
}

pub(super) fn trim_slider(
    workspace: &Workspace,
    preview: Preview,
    label: &'static str,
    end: bool,
    length: f32,
) -> Div {
    let document = workspace.document;
    let value = move || match document.get() {
        Some(Document::Video(video)) => {
            let (start, stop) = video.range();
            if end { stop } else { start }.as_secs_f32()
        }
        _ => 0.0,
    };
    let workspace = workspace.clone();
    let change = move |seconds: f32| {
        let time = Duration::from_secs_f32(seconds.max(0.0));
        workspace.document.update(|document| {
            if let Some(Document::Video(video)) = document {
                if end {
                    video.end_at(time);
                } else {
                    video.start_at(time);
                }
            }
        });
        seek(&workspace, preview, time);
    };
    line()
        .child(div().w(60.0).child(text(label)))
        .child(slider(Binding::new(value, change), 0.0_f32, length).w(440.0))
        .child(text(move || format!("{:.2} 秒", value())))
}

#[derive(Clone, Copy)]
struct GifFields {
    looping: Signal<usize>,
    width: Signal<u32>,
    megabytes: Signal<u64>,
}

impl GifFields {
    fn choice(self) -> GifChoice {
        let looping = [Looping::Forever, Looping::Once, Looping::PingPong];
        let megabytes = self.megabytes.get_untracked();
        GifChoice {
            looping: looping[self.looping.get_untracked()],
            width: self.width.get_untracked(),
            max_bytes: (megabytes > 0).then(|| megabytes * 1_000_000),
        }
    }
}

fn gif_options(fields: GifFields) -> Div {
    let looping = ["無限ループ", "1回再生", "往復"]
        .into_iter()
        .enumerate()
        .fold(line(), |row, (index, label)| {
            row.child(radio(fields.looping, index, label))
        });
    let width = [320, 480, 640].into_iter().fold(line(), |row, width| {
        row.child(radio(fields.width, width, format!("横{width}px")))
    });
    let size = [(0, "上限なし"), (5, "5MB"), (10, "10MB"), (15, "15MB")]
        .into_iter()
        .fold(line(), |row, (megabytes, label)| {
            row.child(radio(fields.megabytes, megabytes, label))
        });
    div()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .child(looping)
        .child(width)
        .child(size)
}

fn save_video(workspace: &Workspace, gif: Option<GifChoice>) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let client = workspace.client.clone();
    let extension = if gif.is_some() { "gif" } else { "mp4" };
    let name = output_path(&tools.save_root, video.path(), extension);
    in_background(workspace, "書き出し中", move || {
        let (kind, detail) = match gif {
            Some(choice) => {
                let report = video
                    .save_gif(&tools, choice, &name)
                    .map_err(|e| e.to_string())?;
                let size = report.bytes as f64 / 1e6;
                let detail = format!("{}×{}、{size:.2}MB", report.width, report.height);
                ("gif", detail)
            }
            None => {
                video.save_video(&tools, &name).map_err(|e| e.to_string())?;
                ("replay", "MP4".to_owned())
            }
        };
        client.add_capture(kind, &name).map_err(|e| e.to_string())?;
        Ok(format!("保存しました（{detail}）: {}", name.display()))
    });
}

fn video_controls(workspace: Workspace, preview: Preview, video: &Video) -> Div {
    let length = video.duration().as_secs_f32();
    seek(&workspace, preview, video.range().0);
    let fields = GifFields {
        looping: signal(0),
        width: signal(640),
        megabytes: signal(0),
    };
    let (mp4, gif) = (workspace.clone(), workspace.clone());
    section("動画")
        .child(trim_slider(&workspace, preview, "開始", false, length))
        .child(trim_slider(&workspace, preview, "終了", true, length))
        .child(shapes(&workspace))
        .child(primary_button("MP4で保存").on_click(move |_| save_video(&mp4, None)))
        .child(gif_options(fields))
        .child(
            button("GIFで保存（最長15秒）")
                .on_click(move |_| save_video(&gif, Some(fields.choice()))),
        )
}

fn panel(workspace: Workspace) -> Div {
    let Some(document) = workspace.document.get_untracked() else {
        return div().child(text(
            "「最近の撮影」から開くか、ファイルをここへドロップしてください",
        ));
    };
    let preview = Preview::new();
    let controls = match &document {
        Document::Still(_) => still_controls(workspace.clone(), preview),
        Document::Video(video) => video_controls(workspace.clone(), preview, video),
    };
    div()
        .flex()
        .flex_col()
        .gap(14.0_f32)
        .child(picture_area(workspace, preview))
        .child(controls)
}

pub(super) fn editor(workspace: Workspace) -> Div {
    let opened = workspace.opened;
    page().child(for_each(
        move || vec![opened.get()],
        |serial| *serial,
        move |_| panel(workspace.clone()),
    ))
}
