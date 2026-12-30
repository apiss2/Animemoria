use std::thread;

use animemoria_stitch::Mode;
use animemoria_ui::{Composite, EditError, PanSource, PanView, compose_pan, extract, output_path};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::editor::{Preview, Workspace, copy, show_picture, video_of};
use super::{anchored, layer, toggle, toolbar};

const VIEW: (usize, usize) = (960, 600);
const COPIED_PIXELS_MAX: usize = 40_000_000;

#[derive(Clone, Copy)]
pub(super) struct PanState {
    pub active: Signal<bool>,
    composite: Signal<Option<Composite>>,
    view: Signal<PanView>,
    busy: Signal<bool>,
    session: Signal<u64>,
}

impl PanState {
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
            pan.view.set(composite.whole(VIEW));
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
        show_picture(holder, &composite.shown(pan.view.get(), VIEW));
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

fn zoom_bar(pan: PanState) -> Div {
    toolbar()
        .child(button("-").on_click(move |_| pan.view.update(|view| view.step *= 2)))
        .child(button("全体").on_click(move |_| {
            if let Some(composite) = pan.composite.get_untracked() {
                pan.view.set(composite.whole(VIEW));
            }
        }))
        .child(button("+").on_click(move |_| {
            pan.view.update(|view| view.step = (view.step / 2).max(1));
        }))
        .child(text(move || {
            pan.composite.get().map_or_else(String::new, |composite| {
                let (width, height) = composite.size();
                format!("{width}×{height}")
            })
        }))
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
                    .add_capture("screenshot", &path)
                    .map_err(|e| e.to_string())
            })
            .and_then(|()| {
                let (width, height) = composite.size();
                if width * height > COPIED_PIXELS_MAX {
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

fn top_bar(workspace: &Workspace) -> Div {
    let composite = workspace.pan.composite;
    let choices = [(Mode::Background, "標準"), (Mode::Seam, "キャラ残す")];
    let row = choices.into_iter().fold(toolbar(), |row, (mode, label)| {
        let workspace = workspace.clone();
        let marked = move || composite.get().is_some_and(|c| c.mode() == mode);
        row.child(toggle(label, marked, move || use_mode(&workspace, mode)))
    });
    let saving = workspace.clone();
    row.child(primary_button("保存").on_click(move |_| save(&saving)))
}

pub(super) fn pan(workspace: Workspace) -> Div {
    let state = workspace.pan;
    let message = workspace.message;
    let ready = signal(state.composite.get_untracked().is_some());
    effect(move || ready.set(state.composite.get().is_some()));
    let back = button("戻る").on_click(move |_| {
        state.clear();
        message.set(String::new());
    });
    let zoom = anchored()
        .left(0.0_f32)
        .right(0.0_f32)
        .bottom(12.0_f32)
        .justify_center()
        .child(show(move || ready.get(), move || zoom_bar(state)));
    let actions = anchored()
        .top(12.0_f32)
        .right(12.0_f32)
        .child(show(move || ready.get(), move || top_bar(&workspace)));
    div()
        .absolute()
        .inset(0.0_f32)
        .pointer_events_auto()
        .bg(rgb(0x0010_1014))
        .child(
            div()
                .absolute()
                .inset(0.0_f32)
                .overflow_hidden()
                .child(show(move || ready.get(), move || result_area(state))),
        )
        .child(
            layer()
                .child(
                    anchored()
                        .top(12.0_f32)
                        .left(12.0_f32)
                        .child(toolbar().child(back)),
                )
                .child(actions)
                .child(zoom),
        )
}
