use std::rc::Rc;
use std::thread;

use animemoria_core::PixelRect;
use animemoria_stitch::Mode;
use animemoria_ui::{
    Composite, Crop, EditError, PanSource, PanView, compose_pan, extract, output_path,
};
use anti_webui::prelude::*;

use super::canvas::{Shown, canvas};
use super::chrome::{group, main_tool, separator, stage, status, tool, top_bar};
use super::crop_bar::{Cropper, crop_bar, crop_button, picture_area};
use super::editor::{
    Finished, Preview, Workspace, after_saving, bin_button, copy, in_background as report, leave,
    show_picture, source_of, video_of,
};
use super::icons;

#[derive(Clone, Copy)]
pub(super) struct PanState {
    pub active: Signal<bool>,
    composite: Signal<Option<Composite>>,
    view: Signal<PanView>,
    crop: Signal<Option<Crop>>,
    cropping: Signal<bool>,
    busy: Signal<bool>,
    session: Signal<u64>,
}

impl PanState {
    const VIEW: (usize, usize) = (1920, 1600);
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
            crop: signal(None),
            cropping: signal(false),
            busy: signal(false),
            session: signal(0),
        }
    }

    pub fn clear(self) {
        self.active.set(false);
        self.composite.set(None);
        self.crop.set(None);
        self.cropping.set(false);
        self.busy.set(false);
        self.session.update(|session| *session += 1);
    }
}

impl PanState {
    fn area(self) -> Option<PixelRect> {
        self.crop.get().map(|crop| crop.rect())
    }

    fn fit(self) {
        if let (Some(composite), Some(area)) = (self.composite.get_untracked(), self.area()) {
            self.view.set(composite.whole(area, Self::VIEW));
        }
    }

    fn adopt(self, composite: Composite) {
        let crop = composite.crop();
        let cut = self.crop.get_untracked().is_none_or(|old| !old.whole());
        self.crop.set(Some(crop));
        if cut {
            self.view.set(composite.whole(crop.rect(), Self::VIEW));
        }
        self.composite.set(Some(composite));
    }

    fn cropper(self) -> Cropper {
        Cropper {
            on: self.cropping,
            read: Rc::new(move || self.crop.get()),
            write: Rc::new(move |crop| self.crop.set(Some(crop))),
        }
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
        move |composite| pan.adopt(composite),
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
        move |composite| pan.adopt(composite),
    );
}

fn result_area(pan: PanState) -> Div {
    let serial = signal(0_u64);
    let rendered = signal(Shown::default());
    effect(move || {
        let (Some(composite), Some(area)) = (pan.composite.get(), pan.area()) else {
            return;
        };
        let holder = Preview::new();
        show_picture(
            holder,
            &composite.shown(area, pan.view.get(), PanState::VIEW),
        );
        let mut shown = holder.shown.get_untracked();
        serial.update(|s| *s += 1);
        shown.serial = serial.get_untracked();
        rendered.set(shown);
    });
    let held = signal(None::<PanView>);
    let room = signal((0.0_f32, 0.0_f32));
    let zoom = move || {
        let ((width, height), (across, down)) =
            (room.get_untracked(), rendered.get_untracked().size);
        let zoom = (width / across as f32).min(height / down as f32);
        if zoom > 0.0 { zoom } else { 1.0 }
    };
    div().size_full().child(
        canvas(move || rendered.get())
            .size_full()
            .on_pointer_move(move |event| {
                room.set((event.rect.width as f32, event.rect.height as f32))
            })
            .grab_threshold(0.0)
            .on_grab(move |event| {
                if event.phase == GrabPhase::Start {
                    held.set(Some(pan.view.get_untracked()));
                }
                if let (Some(from), Some(area)) = (held.get_untracked(), pan.area()) {
                    let total = (event.total.x, event.total.y);
                    pan.view.set(from.dragged(area, total, zoom()));
                }
            }),
    )
}

fn crop_area(pan: PanState) -> Div {
    let preview = Preview::new();
    effect(move || {
        let Some(composite) = pan.composite.get() else {
            return;
        };
        let whole = composite.crop().rect();
        let view = composite.whole(whole, PanState::VIEW);
        show_picture(preview, &composite.shown(whole, view, PanState::VIEW));
    });
    picture_area(pan.cropper(), preview)
}

fn zoom_group(pan: PanState) -> Div {
    group()
        .child(tool(icons::zoom_out(), "縮小", move || {
            pan.view.update(|view| view.step *= 2);
        }))
        .child(tool(icons::fit(), "全体表示", move || {
            pan.fit();
        }))
        .child(tool(icons::zoom_in(), "拡大", move || {
            pan.view.update(|view| view.step = (view.step / 2).max(1));
        }))
        .child(text(move || {
            pan.area().map_or_else(String::new, |area| {
                format!("{}×{}", area.width, area.height)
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
                (Mode::Background, "動く要素を除いて再合成")
            } else {
                (Mode::Seam, "標準で再合成")
            };
            tool(icons::recompose(), name, move || use_mode(&workspace, next))
        },
    ))
}

fn copy_composite(workspace: &Workspace) {
    let (Some(composite), Some(area)) = (
        workspace.pan.composite.get_untracked(),
        workspace.pan.area(),
    ) else {
        return;
    };
    let (width, height) = (area.width as usize, area.height as usize);
    if width * height > PanState::COPIED_PIXELS_MAX {
        workspace
            .message
            .set("大きすぎてコピーできません".to_owned());
        return;
    }
    report(workspace, "コピー中", move || {
        copy(&composite.pixels(area)).map(|()| Finished::open("コピーしました"))
    });
}

fn save(workspace: &Workspace) {
    let (Some(composite), Some(area), Some((video, _))) = (
        workspace.pan.composite.get_untracked(),
        workspace.pan.area(),
        video_of(workspace),
    ) else {
        return;
    };
    let (message, busy) = (workspace.message, workspace.pan.busy);
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    let client = workspace.client.clone();
    let path = output_path(video.path(), "png");
    let source = source_of(workspace);
    let report = ui_channel(move |(text, done, close): (String, bool, bool)| {
        message.set(text);
        busy.set(!done);
        if close {
            leave();
        }
    });
    thread::spawn(move || {
        let progress = report.clone();
        let saved = composite
            .save(&path, area, |done| {
                progress.send((format!("保存中 {:.0}%", done * 100.0), false, false));
            })
            .map_err(|e| e.to_string())
            .and_then(|()| {
                client
                    .add_capture("pan", &path, source.origin)
                    .map_err(|e| e.to_string())
            })
            .and_then(|()| {
                let (width, height) = (area.width as usize, area.height as usize);
                if width * height > PanState::COPIED_PIXELS_MAX {
                    return Ok("保存しました");
                }
                copy(&composite.pixels(area)).map(|()| "保存とコピー完了")
            })
            .and_then(|done| after_saving(&client, &source, &path, done.to_owned()));
        let (text, close) = match saved {
            Ok(finished) => (finished.message, finished.close),
            Err(error) => (error, false),
        };
        report.send((text, true, close));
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
    let (composing, copying, binning) = (workspace.clone(), workspace.clone(), workspace.clone());
    let cropper = state.cropper();
    let bar = cropper.clone();
    let cropping = state.cropping;
    let middle = div().flex().child(show(
        move || ready.get(),
        move || {
            let copying = copying.clone();
            group()
                .child(zoom_group(state))
                .child(separator())
                .child(crop_button(&cropper, move || state.fit()))
                .child(recompose(&composing))
                .child(separator())
                .child(tool(icons::copy(), "コピー", move || {
                    copy_composite(&copying);
                }))
                .child(bin_button(&binning))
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
        .child(crop_bar(&bar))
        .child(stage(
            div()
                .absolute()
                .inset(0.0_f32)
                .child(show(
                    move || ready.get() && !cropping.get(),
                    move || result_area(state),
                ))
                .child(show(
                    move || ready.get() && cropping.get(),
                    move || crop_area(state),
                )),
        ))
}
