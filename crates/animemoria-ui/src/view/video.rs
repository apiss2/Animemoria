use std::time::Duration;

use animemoria_gif::Looping;
use animemoria_ui::{Document, GifChoice, Hold, Timeline, Video, output_path};
use anti_webui::prelude::*;

use super::editor::{Preview, Workspace, crop_bar, crop_button, in_background, seek, video_of};
use super::{anchored, floating, layer, line, pan, toolbar};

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
    floating()
        .flex_col()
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
    let name = output_path(video.path(), extension);
    in_background(workspace, "書き出し中", move || {
        let (kind, done) = match gif {
            Some(choice) => {
                let report = video
                    .save_gif(&tools, choice, &name)
                    .map_err(|e| e.to_string())?;
                let size = report.bytes as f64 / 1e6;
                let done = format!(
                    "保存しました {}×{} {size:.2}MB",
                    report.width, report.height
                );
                ("gif", done)
            }
            None => {
                video.save_video(&tools, &name).map_err(|e| e.to_string())?;
                ("replay", "保存しました".to_owned())
            }
        };
        client.add_capture(kind, &name).map_err(|e| e.to_string())?;
        Ok(done)
    });
}

fn gif_popover(workspace: &Workspace, open: Signal<bool>) -> Div {
    let fields = GifFields {
        looping: signal(0),
        width: signal(640),
        megabytes: signal(0),
    };
    let workspace = workspace.clone();
    anchored().top(64.0_f32).right(12.0_f32).child(show(
        move || open.get(),
        move || {
            let workspace = workspace.clone();
            gif_options(fields).child(primary_button("保存").on_click(move |_| {
                open.set(false);
                save_video(&workspace, Some(fields.choice()));
            }))
        },
    ))
}

fn state(document: Signal<Option<Document>>) -> Option<(Timeline, Duration)> {
    match document.get() {
        Some(Document::Video(video)) => Some((timeline(&video), video.position())),
        _ => None,
    }
}

fn timeline(video: &Video) -> Timeline {
    Timeline {
        duration: video.duration(),
        range: video.range(),
    }
}

fn mark(
    document: Signal<Option<Document>>,
    span: impl Fn(Timeline, Duration) -> (f32, f32) + 'static,
) -> Div {
    div()
        .absolute()
        .pointer_events_none()
        .dyn_style(move |style| {
            let (from, to) = state(document).map_or((0.0, 0.0), |(line, at)| span(line, at));
            style
                .left(Length::Percent(from * 100.0))
                .w(Length::Percent((to - from) * 100.0))
        })
}

fn knob(
    document: Signal<Option<Document>>,
    color: u32,
    at: impl Fn(Timeline, Duration) -> Duration + 'static,
) -> Div {
    mark(document, move |line, position| {
        let place = line.fraction(at(line, position));
        (place, place)
    })
    .top(4.0_f32)
    .h(20.0_f32)
    .child(
        div()
            .absolute()
            .left(-4.0_f32)
            .w(8.0_f32)
            .h(20.0_f32)
            .rounded(3.0_f32)
            .bg(rgb(color))
            .pointer_events_auto(),
    )
}

fn scrubber(workspace: Workspace, preview: Preview) -> Div {
    let held = signal(Hold::Position);
    let document = workspace.document;
    let track = div()
        .absolute()
        .top(11.0_f32)
        .left(0.0_f32)
        .right(0.0_f32)
        .h(6.0_f32)
        .rounded(3.0_f32)
        .bg(rgb(0x00b9_bec8))
        .pointer_events_none();
    let selection = mark(document, |line, _| {
        (line.fraction(line.range.0), line.fraction(line.range.1))
    })
    .top(11.0_f32)
    .h(6.0_f32)
    .bg(rgb(0x00eb_5a8c));
    div()
        .relative()
        .w_full()
        .h(28.0_f32)
        .child(track)
        .child(selection)
        .child(knob(document, 0x00eb_5a8c, |line, _| line.range.0))
        .child(knob(document, 0x00eb_5a8c, |line, _| line.range.1))
        .child(knob(document, 0x001f_2328, |_, position| position))
        .grab_threshold(0.0)
        .on_grab(move |event| {
            let Some((video, _)) = video_of(&workspace) else {
                return;
            };
            let line = timeline(&video);
            let (x, width) = (f64::from(event.local.x), f64::from(event.rect.width));
            if event.phase == GrabPhase::Start {
                held.set(line.hold(x, width));
            }
            let time = line.time(x, width);
            workspace.document.update(|document| {
                if let Some(Document::Video(video)) = document {
                    video.drag(held.get_untracked(), time);
                }
            });
            if let Some((video, _)) = video_of(&workspace) {
                seek(&workspace, preview, video.position());
            }
        })
}

fn seek_bar(workspace: Workspace, preview: Preview) -> Div {
    let (document, cropping) = (workspace.document, workspace.cropping);
    anchored()
        .left(12.0_f32)
        .right(12.0_f32)
        .bottom(12.0_f32)
        .flex_col()
        .child(show(
            move || !cropping.get(),
            move || {
                let position = move || {
                    state(document).map_or_else(String::new, |(line, at)| {
                        format!(
                            "{:.2} / {:.2} 秒",
                            at.as_secs_f32(),
                            line.duration.as_secs_f32()
                        )
                    })
                };
                let range = move || {
                    state(document).map_or_else(String::new, |(line, _)| {
                        format!(
                            "{:.2} 〜 {:.2} 秒",
                            line.range.0.as_secs_f32(),
                            line.range.1.as_secs_f32()
                        )
                    })
                };
                floating()
                    .flex_col()
                    .child(scrubber(workspace.clone(), preview))
                    .child(
                        line()
                            .justify_between()
                            .child(text(position))
                            .child(text(range)),
                    )
            },
        ))
}

pub(super) fn overlays(workspace: Workspace, preview: Preview, video: &Video) -> Div {
    seek(&workspace, preview, video.position());
    let gif = signal(false);
    let cropping = workspace.cropping;
    let (saving, composing, shown) = (workspace.clone(), workspace.clone(), workspace.clone());
    let bar = toolbar()
        .child(crop_button(&workspace, move || gif.set(false)))
        .child(button("GIF").on_click(move |_| {
            cropping.set(false);
            gif.update(|open| *open = !*open);
        }))
        .child(button("パン合成").on_click(move |_| {
            cropping.set(false);
            gif.set(false);
            pan::open(&composing);
        }))
        .child(primary_button("保存").on_click(move |_| save_video(&saving, None)));
    let active = workspace.pan.active;
    layer()
        .child(anchored().top(12.0_f32).right(12.0_f32).child(bar))
        .child(crop_bar(&workspace))
        .child(gif_popover(&workspace, gif))
        .child(seek_bar(workspace, preview))
        .child(show(
            move || active.get(),
            move || pan::pan(shown.clone(), preview),
        ))
}
