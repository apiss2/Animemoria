use std::ops::Range;
use std::thread;
use std::time::Duration;

use animemoria_media::Picture;
use animemoria_stitch::{Area, Mode, Reason};
use animemoria_ui::{
    Composite, Crop, Document, EditError, PanSource, PanView, candidates, compose_pan, extract,
    output_path,
};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::editor::{Preview, Workspace, copy, drag, seek, show_picture, video_of};
use super::{anchored, column, floating, layer, line, toggle, toolbar};

const VIEW: (usize, usize) = (960, 600);
const PANEL: f32 = 260.0;
const COPIED_PIXELS_MAX: usize = 40_000_000;

#[derive(Clone, Copy)]
pub(super) struct PanState {
    pub active: Signal<bool>,
    adjusting: Signal<bool>,
    mask: Signal<Option<Crop>>,
    found: Signal<Vec<Range<Duration>>>,
    composite: Signal<Option<Composite>>,
    masks: Signal<Vec<Area>>,
    selected: Signal<usize>,
    view: Signal<PanView>,
    outlined: Signal<bool>,
    busy: Signal<bool>,
}

impl PanState {
    pub fn new() -> Self {
        Self {
            active: signal(false),
            adjusting: signal(false),
            mask: signal(None),
            found: signal(Vec::new()),
            composite: signal(None),
            masks: signal(Vec::new()),
            selected: signal(0),
            view: signal(PanView {
                x: 0,
                y: 0,
                step: 1,
            }),
            outlined: signal(false),
            busy: signal(false),
        }
    }

    pub fn clear(self) {
        self.active.set(false);
        self.masks.set(Vec::new());
        self.selected.set(0);
        self.reset();
    }

    fn reset(self) {
        self.adjusting.set(false);
        self.mask.set(None);
        self.found.set(Vec::new());
        self.composite.set(None);
        self.outlined.set(false);
    }
}

fn reason(reason: Reason) -> &'static str {
    match reason {
        Reason::Unreliable => "動きを特定できません",
        Reason::Cut => "カットの切り替わり",
        Reason::Zoom => "ズーム",
        Reason::Rotation => "回転",
        Reason::Layers => "背景の速さが複数",
        Reason::Fade => "フェード",
    }
}

fn in_background<T: Send + 'static>(
    workspace: &Workspace,
    waiting: &str,
    job: impl FnOnce() -> Result<T, EditError> + Send + 'static,
    then: impl Fn(T) + 'static,
) {
    let (message, busy) = (workspace.message, workspace.pan.busy);
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    message.set(waiting.to_owned());
    let done = ui_channel(move |result: Result<T, String>| {
        busy.set(false);
        match result {
            Ok(value) => {
                message.set(String::new());
                then(value);
            }
            Err(error) => message.set(error),
        }
    });
    thread::spawn(move || done.send(job().map_err(|e| e.to_string())));
}

fn present(workspace: &Workspace, composite: Composite) {
    let pan = workspace.pan;
    let last = composite.count() - 1;
    pan.selected
        .update(|selected| *selected = (*selected).min(last));
    pan.composite.set(Some(composite));
    workspace.keyboard.focus();
}

fn find_cuts(workspace: &Workspace) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let found = workspace.pan.found;
    let message = workspace.message;
    in_background(
        workspace,
        "カット点を検出中",
        move || candidates(&tools, &video),
        move |segments: Vec<Range<Duration>>| {
            if segments.is_empty() {
                message.set("動く区間がありません".to_owned());
            }
            found.set(segments);
        },
    );
}

fn compose(workspace: &Workspace) {
    let Some((video, tools)) = video_of(workspace) else {
        return;
    };
    let source = PanSource::new(&video);
    let masks = workspace.pan.masks.get_untracked();
    let shown = workspace.clone();
    in_background(
        workspace,
        "合成中",
        move || compose_pan(extract(&tools, &source)?, &masks),
        move |composite: Composite| {
            shown.pan.selected.set(0);
            let doubtful = !composite.approved() || !composite.doubts().is_empty();
            shown.pan.adjusting.set(doubtful);
            shown.pan.view.set(composite.whole(VIEW));
            present(&shown, composite);
        },
    );
}

fn revise(
    workspace: &Workspace,
    change: impl FnOnce(&mut Composite) -> Result<(), EditError> + Send + 'static,
) {
    let Some(mut composite) = workspace.pan.composite.get_untracked() else {
        return;
    };
    let shown = workspace.clone();
    in_background(
        workspace,
        "反映中",
        move || change(&mut composite).map(|()| composite),
        move |composite| present(&shown, composite),
    );
}

fn select(pan: PanState, index: usize) {
    pan.selected.set(index);
    pan.outlined.set(true);
}

pub(super) fn open(workspace: &Workspace) {
    workspace.pan.reset();
    workspace.pan.active.set(true);
    workspace.keyboard.focus();
    compose(workspace);
}

fn step(pan: PanState, by: isize) {
    if let Some(composite) = pan.composite.get_untracked() {
        let last = composite.count() - 1;
        pan.selected
            .update(|s| *s = s.saturating_add_signed(by).min(last));
        pan.outlined.set(true);
    }
}

fn direction(key: &Key) -> Option<(f64, f64)> {
    match key {
        Key::Named(NamedKey::ArrowLeft) => Some((-1.0, 0.0)),
        Key::Named(NamedKey::ArrowRight) => Some((1.0, 0.0)),
        Key::Named(NamedKey::ArrowUp) => Some((0.0, -1.0)),
        Key::Named(NamedKey::ArrowDown) => Some((0.0, 1.0)),
        _ => None,
    }
}

pub(super) fn arrow(workspace: &Workspace, event: &KeyboardEvent) {
    let Some((dx, dy)) = direction(&event.key) else {
        return;
    };
    if !workspace.pan.adjusting.get_untracked() {
        return;
    }
    event.prevent_default();
    let by = if event.modifiers.shift { 10.0 } else { 1.0 };
    let index = workspace.pan.selected.get_untracked();
    workspace.pan.outlined.set(true);
    revise(workspace, move |c| c.nudge(index, dx * by, dy * by));
}

fn detection(workspace: &Workspace, preview: Preview) -> Div {
    let finding = workspace.clone();
    let choosing = workspace.clone();
    let found = workspace.pan.found;
    column()
        .gap(6.0_f32)
        .child(div().child(button("カット点を検出").on_click(move |_| find_cuts(&finding))))
        .child(for_each(
            move || found.get(),
            |range| (range.start, range.end),
            move |range| candidate(choosing.clone(), preview, range),
        ))
}

fn candidate(workspace: Workspace, preview: Preview, range: Range<Duration>) -> Div {
    let label = format!(
        "{:.2} 〜 {:.2} 秒",
        range.start.as_secs_f32(),
        range.end.as_secs_f32()
    );
    div().child(button(label).on_click(move |_| {
        workspace.document.update(|document| {
            if let Some(Document::Video(video)) = document {
                video.start_at(range.start);
                video.end_at(range.end);
            }
        });
        seek(&workspace, preview, range.start);
        compose(&workspace);
    }))
}

fn outline(composite: &Composite, pan: PanState, view: PanView, picture: (u32, u32)) -> [f32; 4] {
    if !pan.outlined.get() || !pan.adjusting.get() {
        return [0.0; 4];
    }
    let rect = composite.outline(pan.selected.get());
    let across = (picture.0 as usize * view.step) as f32;
    let down = (picture.1 as usize * view.step) as f32;
    [
        (rect.x as f32 - view.x as f32) / across,
        (rect.y as f32 - view.y as f32) / down,
        rect.width as f32 / across,
        rect.height as f32 / down,
    ]
}

fn drawing(pan: PanState, composite: &Composite) -> (Picture, [f32; 4]) {
    if let Some(mask) = pan.mask.get() {
        let ratios = mask.ratios();
        let frame = [ratios.x, ratios.y, ratios.width, ratios.height].map(|v| v as f32);
        return (composite.frame(0), frame);
    }
    let view = pan.view.get();
    let picture = composite.shown(view, VIEW);
    let frame = outline(composite, pan, view, (picture.width, picture.height));
    (picture, frame)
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

fn result_area(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let serial = signal(0_u64);
    let rendered = signal(Shown::default());
    effect(move || {
        let Some(composite) = pan.composite.get() else {
            return;
        };
        let (picture, frame) = drawing(pan, &composite);
        let holder = Preview::new();
        show_picture(holder, &picture);
        let mut shown = holder.shown.get_untracked();
        serial.update(|s| *s += 1);
        shown.serial = serial.get_untracked();
        shown.crop = frame;
        rendered.set(shown);
    });
    let held = signal(None::<PanView>);
    let masked = signal(None);
    div().size_full().child(
        canvas(move || rendered.get())
            .size_full()
            .grab_threshold(0.0)
            .on_grab(move |event| {
                if let Some(mask) = pan.mask.get_untracked() {
                    drag(mask, masked, event, |next| pan.mask.set(Some(next)));
                    return;
                }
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

fn state_of(composite: &Composite, index: usize) -> String {
    let mut text = format!("コマ {} / {}", index + 1, composite.count());
    if composite.excluded(index) {
        text += "　除外中";
    }
    if composite.reference(index) {
        text += "　基準";
    }
    text
}

fn frame_controls(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let label = move || {
        pan.composite.get().map_or_else(String::new, |composite| {
            state_of(&composite, pan.selected.get())
        })
    };
    let (excluding, referring) = (workspace.clone(), workspace.clone());
    column()
        .gap(6.0_f32)
        .child(
            line()
                .child(button("◀").on_click(move |_| step(pan, -1)))
                .child(button("▶").on_click(move |_| step(pan, 1)))
                .child(text(label)),
        )
        .child(
            line()
                .child(button("除外").on_click(move |_| {
                    let index = excluding.pan.selected.get_untracked();
                    revise(&excluding, move |c| c.toggle_excluded(index));
                }))
                .child(button("基準").on_click(move |_| {
                    let index = referring.pan.selected.get_untracked();
                    revise(&referring, move |c| c.toggle_reference(index));
                })),
        )
}

fn modes(workspace: &Workspace) -> Div {
    let choices = [
        (Mode::Background, "背景"),
        (Mode::Seam, "継ぎ目"),
        (Mode::Keep(Vec::new()), "キャラ"),
    ];
    let composite = workspace.pan.composite;
    choices
        .into_iter()
        .fold(line().gap(6.0_f32), |row, (mode, label)| {
            let workspace = workspace.clone();
            let chosen = std::mem::discriminant(&mode);
            let marked = move || {
                composite
                    .get()
                    .is_some_and(|c| std::mem::discriminant(c.mode()) == chosen)
            };
            row.child(toggle(label, marked, move || {
                let mode = mode.clone();
                revise(&workspace, move |c| c.use_mode(mode));
            }))
        })
}

fn doubts(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let approving = workspace.clone();
    column()
        .gap(6.0_f32)
        .child(for_each(
            move || pan.composite.get().map_or_else(Vec::new, |c| c.doubts()),
            |(index, doubt)| (*index, reason(*doubt)),
            move |(index, doubt)| {
                let label = format!("{}: {}", index + 1, reason(doubt));
                div().child(button(label).on_click(move |_| select(pan, index)))
            },
        ))
        .child(show(
            move || pan.composite.get().is_some_and(|c| !c.approved()),
            move || {
                let workspace = approving.clone();
                primary_button("確定").on_click(move |_| {
                    revise(&workspace, |c| {
                        c.approve();
                        Ok(())
                    });
                })
            },
        ))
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

fn starting_mask(composite: &Composite) -> Crop {
    let bounds = composite.source_size();
    let whole = Crop::full(bounds).rect();
    Crop::new(
        bounds,
        animemoria_core::PixelRect {
            x: whole.width * 3 / 8,
            y: whole.height * 3 / 8,
            width: whole.width / 4,
            height: whole.height / 4,
        },
    )
}

fn rematch(workspace: &Workspace) {
    let Some(composite) = workspace.pan.composite.get_untracked() else {
        return;
    };
    let frames = composite.frames().to_vec();
    let masks = workspace.pan.masks.get_untracked();
    let shown = workspace.clone();
    in_background(
        workspace,
        "再合成中",
        move || compose_pan(frames, &masks),
        move |composite| present(&shown, composite),
    );
}

fn add_mask(workspace: &Workspace) {
    let Some(mask) = workspace.pan.mask.get_untracked() else {
        return;
    };
    let rect = mask.rect();
    workspace.pan.masks.update(|masks| {
        masks.push(Area {
            x: rect.x as usize,
            y: rect.y as usize,
            width: rect.width as usize,
            height: rect.height as usize,
        });
    });
    rematch(workspace);
}

fn mask_actions(workspace: &Workspace) -> Div {
    let masks = workspace.pan.masks;
    let (adding, clearing) = (workspace.clone(), workspace.clone());
    line()
        .gap(6.0_f32)
        .child(button("追加").on_click(move |_| add_mask(&adding)))
        .child(button("消去").on_click(move |_| {
            clearing.pan.masks.set(Vec::new());
            rematch(&clearing);
        }))
        .child(text(move || format!("{} 件", masks.get().len())))
}

fn mask_section(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let shown = workspace.clone();
    let marked = move || pan.mask.get().is_some();
    column()
        .gap(6.0_f32)
        .child(toggle("マスク指定", marked, move || {
            let next = match pan.mask.get_untracked() {
                Some(_) => None,
                None => pan.composite.get_untracked().as_ref().map(starting_mask),
            };
            pan.mask.set(next);
        }))
        .child(show(marked, move || mask_actions(&shown)))
}

fn panel(workspace: &Workspace, preview: Preview, ready: Signal<bool>) -> Div {
    let built = workspace.clone();
    floating()
        .flex_col()
        .w(PANEL)
        .min_h(0.0_f32)
        .overflow_y_scroll()
        .child(show(
            move || ready.get(),
            move || {
                column()
                    .child(modes(&built))
                    .child(doubts(&built))
                    .child(frame_controls(&built))
                    .child(mask_section(&built))
            },
        ))
        .child(detection(workspace, preview))
}

fn top_bar(workspace: &Workspace, ready: Signal<bool>) -> Div {
    let pan = workspace.pan;
    let (saving, focusing) = (workspace.clone(), workspace.keyboard);
    let adjust = toggle(
        "調整",
        move || pan.adjusting.get(),
        move || {
            pan.adjusting.update(|open| *open = !*open);
            pan.mask.set(None);
            pan.outlined.set(false);
            focusing.focus();
        },
    );
    anchored()
        .top(12.0_f32)
        .right(12.0_f32)
        .child(toolbar().child(adjust).child(show(
            move || ready.get(),
            move || {
                let workspace = saving.clone();
                primary_button("保存").on_click(move |_| save(&workspace))
            },
        )))
}

pub(super) fn pan(workspace: Workspace, preview: Preview) -> Div {
    let state = workspace.pan;
    let (drawn, adjusted) = (workspace.clone(), workspace.clone());
    let keyboard = workspace.keyboard;
    let ready = signal(state.composite.get_untracked().is_some());
    effect(move || ready.set(state.composite.get().is_some()));
    let result = div()
        .absolute()
        .dyn_style(move |style| {
            let (top, right) = if state.mask.get().is_some() {
                (64.0_f32, PANEL + 28.0)
            } else {
                (0.0, 0.0)
            };
            style.top(top).right(right).bottom(0.0_f32).left(0.0_f32)
        })
        .overflow_hidden()
        .child(show(move || ready.get(), move || result_area(&drawn)));
    let back = button("戻る").on_click(move |_| {
        state.active.set(false);
        keyboard.focus();
    });
    let zoom = anchored()
        .left(0.0_f32)
        .right(0.0_f32)
        .bottom(12.0_f32)
        .justify_center()
        .child(show(
            move || ready.get() && state.mask.get().is_none(),
            move || zoom_bar(state),
        ));
    let side = anchored()
        .top(64.0_f32)
        .right(12.0_f32)
        .bottom(12.0_f32)
        .flex_col()
        .child(show(
            move || state.adjusting.get(),
            move || panel(&adjusted, preview, ready),
        ));
    div()
        .absolute()
        .inset(0.0_f32)
        .pointer_events_auto()
        .bg(rgb(0x0010_1014))
        .child(result)
        .child(
            layer()
                .child(
                    anchored()
                        .top(12.0_f32)
                        .left(12.0_f32)
                        .child(toolbar().child(back)),
                )
                .child(top_bar(&workspace, ready))
                .child(zoom)
                .child(side),
        )
}
