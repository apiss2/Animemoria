use std::time::Duration;

use animemoria_gif::{GifQuality, Looping};
use animemoria_ui::{Document, GifChoice, GifSize, Hold, Palette, Timeline, Video, output_path};
use anti_webui::prelude::*;

use super::chrome::{
    group, main_tool, rule, selectable, separator, stage, status, strip, tool, top_bar,
};
use super::crop_bar::{Cropper, crop_bar, crop_button, picture_area};
use super::editor::{
    Preview, Workspace, after_saving, bin_button, copy, in_background, seek, source_of, video_of,
};
use super::{anchored, icons, line, pan};

#[derive(Clone, Copy)]
struct GifFields {
    looping: Signal<Looping>,
    size: Signal<GifSize>,
    quality: Signal<GifQuality>,
}

impl GifFields {
    fn new(choice: GifChoice) -> Self {
        Self {
            looping: signal(choice.looping),
            size: signal(choice.size),
            quality: signal(choice.quality),
        }
    }

    fn choice(self) -> GifChoice {
        GifChoice {
            looping: self.looping.get_untracked(),
            size: self.size.get_untracked(),
            quality: self.quality.get_untracked(),
        }
    }
}

fn choices<T: Copy + PartialEq + 'static>(
    label: &'static str,
    chosen: Signal<T>,
    options: impl IntoIterator<Item = (T, &'static str)>,
) -> Div {
    let named = line().child(div().w(48.0).flex_none().child(text(label)));
    options.into_iter().fold(named, |row, (value, name)| {
        row.child(radio(chosen, value, name))
    })
}

fn gif_options(fields: GifFields) -> Div {
    let looping = [
        (Looping::Forever, "無限ループ"),
        (Looping::Once, "1回再生"),
        (Looping::PingPong, "往復"),
    ];
    let size = [
        (GifSize::Small, "小"),
        (GifSize::Medium, "中"),
        (GifSize::Large, "大"),
        (GifSize::Original, "元サイズ"),
    ];
    let quality = [
        (GifQuality::Low, "低"),
        (GifQuality::Medium, "中"),
        (GifQuality::High, "高"),
        (GifQuality::Best, "最高"),
    ];
    div()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .p(12.0_f32)
        .rounded(6.0_f32)
        .border(1.0_f32)
        .shadow_md()
        .pointer_events_auto()
        .dyn_style(|s| s.bg(theme().overlay).border_color(theme().border))
        .child(choices("再生", fields.looping, looping))
        .child(choices("サイズ", fields.size, size))
        .child(choices("品質", fields.quality, quality))
}

fn save_video(workspace: &Workspace, gif: Option<GifChoice>) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let client = workspace.client.clone();
    let extension = if gif.is_some() { "gif" } else { "mp4" };
    let name = output_path(video.path(), extension);
    let source = source_of(workspace);
    let reservation = workspace.reservation.clone();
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
        client
            .add_capture(kind, &name, source.origin)
            .map_err(|e| e.to_string())?;
        after_saving(&client, &reservation, &source, &name, &done)
    });
}

fn save_frame(workspace: &Workspace) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let client = workspace.client.clone();
    let name = output_path(video.path(), "png");
    let source = source_of(workspace);
    let reservation = workspace.reservation.clone();
    in_background(workspace, "保存中", move || {
        let picture = video.save_frame(&tools, &name).map_err(|e| e.to_string())?;
        client
            .add_capture("screenshot", &name, source.origin)
            .map_err(|e| e.to_string())?;
        copy(&picture)?;
        after_saving(&client, &reservation, &source, &name, "保存とコピー完了")
    });
}

fn gif_popover(workspace: &Workspace, open: Signal<bool>) -> Div {
    let fields = GifFields::new(GifChoice::default());
    let workspace = workspace.clone();
    anchored()
        .top(52.0_f32)
        .left(0.0_f32)
        .right(0.0_f32)
        .justify_center()
        .child(show(
            move || open.get(),
            move || {
                let workspace = workspace.clone();
                let save = main_tool(icons::save(), "GIF を保存", move || {
                    open.set(false);
                    save_video(&workspace, Some(fields.choice()));
                });
                gif_options(fields).child(line().justify_end().child(save))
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
    color: fn() -> Color,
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
            .dyn_style(move |s| s.bg(color()))
            .pointer_events_auto(),
    )
}

fn accent() -> Color {
    theme().accent
}

fn playhead() -> Color {
    Palette::current().icon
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
        .dyn_style(|s| s.bg(Palette::current().track))
        .pointer_events_none();
    let selection = mark(document, |line, _| {
        (line.fraction(line.range.0), line.fraction(line.range.1))
    })
    .top(11.0_f32)
    .h(6.0_f32)
    .child(div().size_full().dyn_style(|s| s.bg(accent())));
    div()
        .relative()
        .flex_1()
        .min_w(0.0_f32)
        .h(28.0_f32)
        .child(track)
        .child(selection)
        .child(knob(document, accent, |line, _| line.range.0))
        .child(knob(document, accent, |line, _| line.range.1))
        .child(knob(document, playhead, |_, position| position))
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

fn readout(value: impl Fn() -> String + 'static) -> Div {
    div()
        .flex()
        .flex_none()
        .w(172.0_f32)
        .font_family("monospace")
        .child(text(value))
}

fn seek_bar(workspace: Workspace, preview: Preview) -> Div {
    let document = workspace.document;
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
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .child(rule())
        .child(
            strip(51.0)
                .px(16.0_f32)
                .gap(16.0_f32)
                .child(readout(position))
                .child(scrubber(workspace, preview))
                .child(readout(range).justify_end()),
        )
}

pub(super) fn screen(workspace: Workspace, preview: Preview, video: &Video) -> Div {
    seek(&workspace, preview, video.position());
    let gif = signal(false);
    let cropping = workspace.cropping;
    let (saving, composing, shown) = (workspace.clone(), workspace.clone(), workspace.clone());
    let keeping = workspace.clone();
    let cropper = Cropper::of_document(&workspace);
    let middle = group()
        .child(crop_button(&cropper, move || gif.set(false)))
        .child(separator())
        .child(tool(
            icons::still(),
            "このコマを画像で保存",
            move || {
                cropping.set(false);
                gif.set(false);
                save_frame(&keeping);
            },
        ))
        .child(separator())
        .child(tooltip(
            selectable(
                div().px(8.0_f32).child(text("GIF")),
                move || gif.get(),
                move || {
                    cropping.set(false);
                    gif.update(|open| *open = !*open);
                },
            ),
            "GIF を作成",
        ))
        .child(separator())
        .child(tool(icons::panorama(), "パン合成", move || {
            cropping.set(false);
            gif.set(false);
            pan::open(&composing);
        }))
        .child(separator())
        .child(bin_button(&workspace));
    let actions = group().child(main_tool(icons::save(), "保存", move || {
        save_video(&saving, None);
    }));
    let active = workspace.pan.active;
    div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .child(top_bar(status(workspace.message), middle, actions))
        .child(crop_bar(&cropper))
        .child(stage(picture_area(cropper, preview)))
        .child(seek_bar(workspace.clone(), preview))
        .child(gif_popover(&workspace, gif))
        .child(show(move || active.get(), move || pan::pan(shown.clone())))
}
