use std::thread;

use animemoria_stitch::Mode;
use animemoria_ui::{Composite, EditError, PanSource, PanView, compose_pan, extract, output_path};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::chrome::{group, main_tool, separator, stage, status, tool, top_bar};
use super::editor::{Preview, Workspace, copy, in_background as report, show_picture, video_of};
use super::icons;

#[derive(Clone, Copy)]
pub(super) struct PanState {
    pub active: Signal<bool>,
    composite: Signal<Option<Composite>>,
    view: Signal<PanView>,
    busy: Signal<bool>,
    session: Signal<u64>,
}

impl PanState {
    const VIEW: (usize, usize) = (960, 556);
    const COPIED_PIXELS_MAX: usize = 40_000_000;

    pub fn new() -> Self {
        Self {
            active: signal(false),
            composite: signal(None),
            view: signal(PanView {
                x: 0,
                y: 0,
                step: 1,
            }),
            busy: signal(false),
            session: signal(0),
        }
    }

    pub fn clear(self) {
        self.active.set(false);
        self.composite.set(None);
        self.busy.set(false);
        self.session.update(|session| *session += 1);
    }
}

fn in_background(
    workspace: &Workspace,
    waiting: &str,
    job: impl FnOnce() -> Result<Composite, EditError> + Send + 'static,
    then: impl Fn(Composite) + 'static,
) {
    let (message, pan) = (workspace.message, workspace.pan);
    let session = pan.session.get_untracked();
    pan.busy.set(true);
    message.set(waiting.to_owned());
    let done = ui_channel(move |result: Result<Composite, String>| {
        if pan.session.get_untracked() != session {
            return;
        }
        pan.busy.set(false);
        match result {
            Ok(composite) => {
                message.set(String::new());
                then(composite);
            }
            Err(error) => message.set(error),
        }
    });
    thread::spawn(move || done.send(job().map_err(|e| e.to_string())));
}

pub(super) fn open(workspace: &Workspace) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let pan = workspace.pan;
    pan.clear();
    pan.active.set(true);
    let source = PanSource::new(&video);
    in_background(
        workspace,
        "合成中",
        move || compose_pan(extract(&tools, &source)?),
        move |composite| {
            pan.view.set(composite.whole(PanState::VIEW));
            pan.composite.set(Some(composite));
        },
    );
}

fn use_mode(workspace: &Workspace, mode: Mode) {
    let pan = workspace.pan;
    let Some(mut composite) = pan.composite.get_untracked() else {
        return;
    };
    if pan.busy.get_untracked() || composite.mode() == mode {
        return;
    }
    in_background(
        workspace,
        "反映中",
        move || composite.use_mode(mode).map(|()| composite),
        move |composite| pan.composite.set(Some(composite)),
    );
}

fn scroll(pan: PanState, from: PanView, total: PointF) {
    let Some(composite) = pan.composite.get_untracked() else {
        return;
    };
    let (across, down) = composite.size();
    let moved = |start: usize, by: f32, length: usize| {
        let next = start as f64 - f64::from(by) * from.step as f64;
        next.clamp(0.0, length.saturating_sub(1) as f64) as usize
    };
    pan.view.set(PanView {
        x: moved(from.x, total.x, across),
        y: moved(from.y, total.y, down),
        ..from
    });
}

fn result_area(pan: PanState) -> Div {
    let serial = signal(0_u64);
    let rendered = signal(Shown::default());
    effect(move || {
        let Some(composite) = pan.composite.get() else {
            return;
        };
        let holder = Preview::new();
        show_picture(holder, &composite.shown(pan.view.get(), PanState::VIEW));
        let mut shown = holder.shown.get_untracked();
        serial.update(|s| *s += 1);
        shown.serial = serial.get_untracked();
        rendered.set(shown);
    });
    let held = signal(None::<PanView>);
    div().size_full().child(
        canvas(move || rendered.get())
            .size_full()
            .grab_threshold(0.0)
            .on_grab(move |event| {
                if event.phase == GrabPhase::Start {
                    held.set(Some(pan.view.get_untracked()));
                }
                if let Some(from) = held.get_untracked() {
                    scroll(pan, from, event.total);
                }
            }),
    )
}

fn zoom_group(pan: PanState) -> Div {
    group()
        .child(tool(icons::zoom_out(), "縮小", move || {
            pan.view.update(|view| view.step *= 2);
        }))
        .child(tool(icons::fit(), "全体表示", move || {
            if let Some(composite) = pan.composite.get_untracked() {
                pan.view.set(composite.whole(PanState::VIEW));
            }
        }))
        .child(tool(icons::zoom_in(), "拡大", move || {
            pan.view.update(|view| view.step = (view.step / 2).max(1));
        }))
        .child(text(move || {
            pan.composite.get().map_or_else(String::new, |composite| {
                let (width, height) = composite.size();
                format!("{width}×{height}")
            })
        }))
}

fn recompose(workspace: &Workspace) -> Div {
    let composite = workspace.pan.composite;
    let workspace = workspace.clone();
    let steady = move || composite.get().is_some_and(|c| c.mode() == Mode::Seam);
    div().flex().child(for_each(
        move || vec![steady()],
        |steady| *steady,
        move |steady| {
            let workspace = workspace.clone();
            let (next, name) = if steady {
                (Mode::Background, "標準で再合成")
            } else {
                (Mode::Seam, "動きを無視して再合成")
            };
            tool(icons::recompose(), name, move || use_mode(&workspace, next))
        },
    ))
}

fn copy_composite(workspace: &Workspace) {
    let Some(composite) = workspace.pan.composite.get_untracked() else {
        return;
    };
    let (width, height) = composite.size();
    if width * height > PanState::COPIED_PIXELS_MAX {
        workspace
            .message
            .set("大きすぎてコピーできません".to_owned());
        return;
    }
    report(workspace, "コピー中", move || {
        copy(&composite.pixels()).map(|()| "コピーしました".to_owned())
    });
}

fn save(workspace: &Workspace) {
    let (Some(composite), Some((video, _))) =
        (workspace.pan.composite.get_untracked(), video_of(workspace))
    else {
        return;
    };
    let (message, busy) = (workspace.message, workspace.pan.busy);
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    let client = workspace.client.clone();
    let path = output_path(video.path(), "png");
    let origin = workspace.origin.get_untracked();
    let report = ui_channel(move |(text, done): (String, bool)| {
        message.set(text);
        busy.set(!done);
    });
    thread::spawn(move || {
        let progress = report.clone();
        let saved = composite
            .save(&path, |done| {
                progress.send((format!("保存中 {:.0}%", done * 100.0), false));
            })
            .map_err(|e| e.to_string())
            .and_then(|()| {
                client
                    .add_capture("pan", &path, origin)
                    .map_err(|e| e.to_string())
            })
            .and_then(|()| {
                let (width, height) = composite.size();
                if width * height > PanState::COPIED_PIXELS_MAX {
                    return Ok("保存しました");
                }
                copy(&composite.pixels()).map(|()| "保存とコピー完了")
            });
        let text = match saved {
            Ok(done) => done.to_owned(),
            Err(error) => error,
        };
        report.send((text, true));
    });
}

fn actions(workspace: &Workspace) -> Div {
    let saving = workspace.clone();
    group().child(main_tool(icons::save(), "保存", move || save(&saving)))
}

pub(super) fn pan(workspace: Workspace) -> Div {
    let state = workspace.pan;
    let message = workspace.message;
    let ready = signal(state.composite.get_untracked().is_some());
    effect(move || ready.set(state.composite.get().is_some()));
    let back = tool(icons::back(), "戻る", move || {
        state.clear();
        message.set(String::new());
    });
    let (composing, copying) = (workspace.clone(), workspace.clone());
    let middle = div().flex().child(show(
        move || ready.get(),
        move || {
            let copying = copying.clone();
            group()
                .child(zoom_group(state))
                .child(separator())
                .child(recompose(&composing))
                .child(separator())
                .child(tool(icons::copy(), "コピー", move || {
                    copy_composite(&copying);
                }))
        },
    ));
    let end = div()
        .flex()
        .child(show(move || ready.get(), move || actions(&workspace)));
    div()
        .absolute()
        .inset(0.0_f32)
        .flex()
        .flex_col()
        .pointer_events_auto()
        .child(top_bar(
            group().child(back).child(status(message)),
            middle,
            end,
        ))
        .child(stage(
            div()
                .absolute()
                .inset(0.0_f32)
                .child(show(move || ready.get(), move || result_area(state))),
        ))
}
