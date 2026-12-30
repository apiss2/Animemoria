use std::ops::Range;
use std::thread;
use std::time::Duration;

use animemoria_stitch::{Area, Mode, Reason};
use animemoria_ui::{
    Composite, Crop, Document, EditError, PanSource, PanView, candidates, compose_pan, extract,
    output_path,
};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::editor::{Preview, Workspace, copy, drag, seek, show_picture, video_of};
use super::{column, line};

const VIEW: (usize, usize) = (600, 600);
const SIDE: f32 = 360.0;
const COPIED_PIXELS_MAX: usize = 40_000_000;

#[derive(Clone, Copy)]
pub(super) struct PanState {
    pub active: Signal<bool>,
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
        self.found.set(Vec::new());
        self.composite.set(None);
        self.masks.set(Vec::new());
        self.selected.set(0);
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

fn select(workspace: &Workspace, index: usize) {
    workspace.pan.selected.set(index);
    workspace.pan.outlined.set(true);
}

pub(super) fn open(workspace: &Workspace) {
    workspace.pan.composite.set(None);
    workspace.pan.found.set(Vec::new());
    workspace.pan.active.set(true);
    compose(workspace);
}

fn detection(workspace: &Workspace, preview: Preview) -> Div {
    let finding = workspace.clone();
    let choosing = workspace.clone();
    let found = workspace.pan.found;
    column()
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

fn result_area(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let serial = signal(0_u64);
    let rendered = signal(Shown::default());
    effect(move || {
        let Some(composite) = pan.composite.get() else {
            return;
        };
        let view = pan.view.get();
        let picture = composite.shown(view, VIEW);
        let outline = pan
            .outlined
            .get()
            .then(|| composite.outline(pan.selected.get()));
        let holder = Preview::new();
        show_picture(holder, &picture);
        let mut shown = holder.shown.get_untracked();
        serial.update(|s| *s += 1);
        shown.serial = serial.get_untracked();
        shown.crop = outline.map_or([0.0; 4], |rect| {
            let across = (picture.width as usize * view.step) as f32;
            let down = (picture.height as usize * view.step) as f32;
            [
                (rect.x as f32 - view.x as f32) / across,
                (rect.y as f32 - view.y as f32) / down,
                rect.width as f32 / across,
                rect.height as f32 / down,
            ]
        });
        rendered.set(shown);
    });
    let held = signal(None::<PanView>);
    div().size_full().child(
        canvas(move || rendered.get())
            .size_full()
            .on_grab(move |event| {
                if event.phase == GrabPhase::Start {
                    held.set(Some(pan.view.get_untracked()));
                }
                if let (Some(from), Some(composite)) =
                    (held.get_untracked(), pan.composite.get_untracked())
                {
                    let (across, down) = composite.size();
                    let moved = |start: usize, by: f32, length: usize| {
                        let next = start as f64 - f64::from(by) * from.step as f64;
                        next.clamp(0.0, length.saturating_sub(1) as f64) as usize
                    };
                    pan.view.set(PanView {
                        x: moved(from.x, event.total.x, across),
                        y: moved(from.y, event.total.y, down),
                        ..from
                    });
                }
            }),
    )
}

fn zoom_controls(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    line()
        .flex_wrap()
        .child(button("全体").on_click(move |_| {
            if let Some(composite) = pan.composite.get_untracked() {
                pan.view.set(composite.whole(VIEW));
            }
        }))
        .child(button("拡大").on_click(move |_| {
            pan.view.update(|view| view.step = (view.step / 2).max(1));
        }))
        .child(button("縮小").on_click(move |_| pan.view.update(|view| view.step *= 2)))
        .child(text("コマの枠"))
        .child(switch(pan.outlined))
        .child(text(move || {
            pan.composite.get().map_or_else(String::new, |composite| {
                let (width, height) = composite.size();
                format!("{width}×{height}")
            })
        }))
}

fn frame_controls(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let label = move || {
        let Some(composite) = pan.composite.get() else {
            return String::new();
        };
        let index = pan.selected.get();
        let mut text = format!("コマ {} / {}", index + 1, composite.count());
        if composite.excluded(index) {
            text += "　除外中";
        }
        if composite.reference(index) {
            text += "　基準";
        }
        for (at, doubt) in composite.doubts() {
            if at == index {
                text += &format!("　要確認: {}", reason(doubt));
            }
        }
        text
    };
    let step = move |by: isize| {
        if let Some(composite) = pan.composite.get_untracked() {
            let last = composite.count() - 1;
            pan.selected
                .update(|s| *s = s.saturating_add_signed(by).min(last));
            pan.outlined.set(true);
        }
    };
    let moves = [
        ("←10", -10.0, 0.0),
        ("←", -1.0, 0.0),
        ("→", 1.0, 0.0),
        ("→10", 10.0, 0.0),
        ("↑10", 0.0, -10.0),
        ("↑", 0.0, -1.0),
        ("↓", 0.0, 1.0),
        ("↓10", 0.0, 10.0),
    ];
    let nudges = moves
        .into_iter()
        .fold(line().flex_wrap(), |row, (label, dx, dy)| {
            let workspace = workspace.clone();
            row.child(button(label).on_click(move |_| {
                let index = workspace.pan.selected.get_untracked();
                revise(&workspace, move |c| c.nudge(index, dx, dy));
            }))
        });
    let (excluding, referring) = (workspace.clone(), workspace.clone());
    div()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .child(
            line()
                .child(button("◀").on_click(move |_| step(-1)))
                .child(button("▶").on_click(move |_| step(1)))
                .child(text(label)),
        )
        .child(nudges)
        .child(
            line()
                .child(button("除外 / 戻す").on_click(move |_| {
                    let index = excluding.pan.selected.get_untracked();
                    revise(&excluding, move |c| c.toggle_excluded(index));
                }))
                .child(button("基準コマ").on_click(move |_| {
                    let index = referring.pan.selected.get_untracked();
                    revise(&referring, move |c| c.toggle_reference(index));
                })),
        )
}

fn modes(workspace: &Workspace) -> Div {
    let choices = [
        (Mode::Background, "背景をきれいに"),
        (Mode::Seam, "継ぎ目でつなぐ"),
        (Mode::Keep(Vec::new()), "基準コマのキャラを残す"),
    ];
    let composite = workspace.pan.composite;
    choices.into_iter().fold(column(), |row, (mode, label)| {
        let workspace = workspace.clone();
        let chosen = std::mem::discriminant(&mode);
        let marked = move || {
            let current = composite
                .get()
                .is_some_and(|c| std::mem::discriminant(c.mode()) == chosen);
            if current {
                format!("● {label}")
            } else {
                label.to_owned()
            }
        };
        row.child(button(marked).on_click(move |_| {
            let mode = mode.clone();
            revise(&workspace, move |c| c.use_mode(mode));
        }))
    })
}

fn doubts(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let listed = workspace.clone();
    let approving = workspace.clone();
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .child(for_each(
            move || pan.composite.get().map_or_else(Vec::new, |c| c.doubts()),
            |(index, doubt)| (*index, reason(*doubt)),
            move |(index, doubt)| {
                let workspace = listed.clone();
                line()
                    .child(button("このコマへ").on_click(move |_| select(&workspace, index)))
                    .child(text(format!("コマ {}: {}", index + 1, reason(doubt))))
            },
        ))
        .child(show(
            move || pan.composite.get().is_some_and(|c| !c.approved()),
            move || {
                let workspace = approving.clone();
                button("確定").on_click(move |_| {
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

fn mask_section(workspace: &Workspace) -> Div {
    let pan = workspace.pan;
    let preview = Preview::new();
    let Some(composite) = pan.composite.get_untracked() else {
        return div();
    };
    show_picture(preview, &composite.frame(0));
    let bounds = composite.source_size();
    let marked = signal(Crop::full(bounds));
    marked.update(|crop| {
        let quarter = Crop::full(bounds).rect();
        let rect = animemoria_core::PixelRect {
            x: quarter.width * 3 / 8,
            y: quarter.height * 3 / 8,
            width: quarter.width / 4,
            height: quarter.height / 4,
        };
        *crop = Crop::new(bounds, rect);
    });
    let held = signal(None);
    let props = move || {
        let mut shown = preview.shown.get();
        let ratios = marked.get().ratios();
        shown.crop = [ratios.x, ratios.y, ratios.width, ratios.height].map(|v| v as f32);
        shown
    };
    let (adding, clearing) = (workspace.clone(), workspace.clone());
    let rematch = |workspace: &Workspace| {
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
    };
    column()
        .child(text("固定マスク"))
        .child(canvas(props).w_full().h(240.0).on_grab(move |event| {
            drag(marked.get_untracked(), held, event, |next| marked.set(next));
        }))
        .child(
            line()
                .child(button("マスク追加").on_click(move |_| {
                    let rect = marked.get_untracked().rect();
                    adding.pan.masks.update(|masks| {
                        masks.push(Area {
                            x: rect.x as usize,
                            y: rect.y as usize,
                            width: rect.width as usize,
                            height: rect.height as usize,
                        });
                    });
                    rematch(&adding);
                }))
                .child(button("マスク消去").on_click(move |_| {
                    clearing.pan.masks.set(Vec::new());
                    rematch(&clearing);
                }))
                .child(text(move || format!("指定中 {} 件", pan.masks.get().len()))),
        )
}

fn adjustments(workspace: &Workspace) -> Div {
    column()
        .child(zoom_controls(workspace))
        .child(doubts(workspace))
        .child(modes(workspace))
        .child(frame_controls(workspace))
        .child(mask_section(workspace))
}

pub(super) fn pan(workspace: Workspace, preview: Preview) -> Div {
    let composite = workspace.pan.composite;
    let (built, drawn, saving) = (workspace.clone(), workspace.clone(), workspace.clone());
    let active = workspace.pan.active;
    let ready = signal(composite.get_untracked().is_some());
    effect(move || ready.set(composite.get().is_some()));
    let result = div()
        .flex_1()
        .h_full()
        .min_w(0.0_f32)
        .overflow_hidden()
        .child(show(move || ready.get(), move || result_area(&drawn)));
    let side = div()
        .w(SIDE)
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap(10.0_f32)
        .p(12.0_f32)
        .overflow_y_scroll()
        .bg(rgb(0x00f5_f6f8))
        .child(
            line()
                .child(button("戻る").on_click(move |_| active.set(false)))
                .child(primary_button("PNG保存").on_click(move |_| save(&saving))),
        )
        .child(detection(&workspace, preview))
        .child(show(move || ready.get(), move || adjustments(&built)));
    div()
        .absolute()
        .inset(0.0_f32)
        .pointer_events_auto()
        .flex()
        .flex_row()
        .bg(rgb(0x0010_1014))
        .child(result)
        .child(side)
}
