use std::rc::Rc;

use animemoria_ui::{Crop, CropDrag, Document, Grip, Shape};
use anti_webui::prelude::*;

use super::canvas::canvas;
use super::chrome::{choice, group, rule, selectable, separator, strip};
use super::editor::{Preview, Workspace};
use super::icons;

#[derive(Clone)]
pub(super) struct Cropper {
    pub on: Signal<bool>,
    pub read: Rc<dyn Fn() -> Option<Crop>>,
    pub write: Rc<dyn Fn(Crop)>,
}

impl Cropper {
    pub fn of_document(workspace: &Workspace) -> Self {
        let document = workspace.document;
        Self {
            on: workspace.cropping,
            read: Rc::new(move || document.get().as_ref().map(crop_of)),
            write: Rc::new(move |crop| {
                document.update(|document| match document {
                    Some(Document::Still(still)) => still.crop = crop,
                    Some(Document::Video(video)) => video.crop = crop,
                    None => {}
                });
            }),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Crop)) {
        if let Some(mut crop) = (self.read)() {
            change(&mut crop);
            (self.write)(crop);
        }
    }
}

fn crop_of(document: &Document) -> Crop {
    match document {
        Document::Still(still) => still.crop,
        Document::Video(video) => video.crop,
    }
}

fn pixel_ratio() -> f64 {
    f64::from(window_scale().0) / 120.0
}

fn cursor(grip: Grip) -> CursorIcon {
    match grip {
        Grip::Corner { .. } => CursorIcon::Crosshair,
        Grip::Left | Grip::Right => CursorIcon::EwResize,
        Grip::Top | Grip::Bottom => CursorIcon::NsResize,
        Grip::Move => CursorIcon::Grab,
    }
}

fn drag(crop: Crop, held: Signal<Option<CropDrag>>, event: &GrabEvent, change: impl FnOnce(Crop)) {
    let area = (f64::from(event.rect.width), f64::from(event.rect.height));
    let at = (f64::from(event.local.x), f64::from(event.local.y));
    if event.phase == GrabPhase::Start {
        held.set(Some(CropDrag::begin(crop, area, at, pixel_ratio())));
    }
    if let Some(dragged) = held.get_untracked() {
        change(dragged.to(at));
    }
}

pub(super) fn picture_area(cropper: Cropper, preview: Preview) -> Div {
    let held = signal(None);
    let hovered = signal(None);
    let on = cropper.on;
    let (shown_crop, hovered_crop, grabbed) = (cropper.clone(), cropper.clone(), cropper);
    let props = move || {
        let mut shown = preview.shown.get();
        shown.crop = (shown_crop.read)().map_or([0.0; 4], |crop| {
            let ratios = crop.ratios();
            let [x, y, width, height] =
                [ratios.x, ratios.y, ratios.width, ratios.height].map(|v| v as f32);
            if on.get() {
                [x, y, width, height]
            } else {
                [x, y, -width, -height]
            }
        });
        shown
    };
    div()
        .absolute()
        .top(0.0_f32)
        .bottom(0.0_f32)
        .left(0.0_f32)
        .right(0.0_f32)
        .child(
            canvas(props)
                .size_full()
                .dyn_style(move |style| {
                    let grip = hovered.get().filter(|_| on.get());
                    style.cursor(grip.map_or(CursorIcon::Default, cursor))
                })
                .on_pointer_move(move |event| {
                    let area = (f64::from(event.rect.width), f64::from(event.rect.height));
                    let at = (f64::from(event.local.x), f64::from(event.local.y));
                    let grip = (hovered_crop.read)()
                        .and_then(|crop| CropDrag::hover(crop, area, at, pixel_ratio()));
                    hovered.set(grip);
                })
                .grab_threshold(0.0)
                .on_grab(move |event| {
                    let Some(crop) = (grabbed.read)().filter(|_| on.get_untracked()) else {
                        return;
                    };
                    drag(crop, held, event, |next| (grabbed.write)(next));
                }),
        )
}

pub(super) fn crop_button(cropper: &Cropper, opening: impl Fn() + Clone + 'static) -> Div {
    let cropping = cropper.on;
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

fn shapes(cropper: &Cropper) -> Div {
    let choices = [
        (Shape::Free, "自由"),
        (Shape::Full, "全体"),
        (Shape::Wide, "16:9"),
        (Shape::Standard, "4:3"),
    ];
    let row = choices.into_iter().fold(group(), |row, (shape, label)| {
        let cropper = cropper.clone();
        row.child(choice(label, move || {
            cropper.change(|crop| crop.shape(shape));
        }))
    });
    let (locking, toggling, sizing) = (cropper.clone(), cropper.clone(), cropper.clone());
    let locked = move || (locking.read)().is_some_and(|crop| crop.locked());
    let size = move || {
        (sizing.read)().map_or_else(String::new, |crop| {
            let rect = crop.rect();
            format!("{}×{}", rect.width, rect.height)
        })
    };
    row.child(selectable(
        div().px(10.0_f32).child(text("比率を固定")),
        locked,
        move || {
            toggling.change(|crop| crop.lock(!crop.locked()));
        },
    ))
    .child(separator())
    .child(
        div()
            .flex()
            .flex_none()
            .justify_center()
            .w(96.0_f32)
            .font_family("monospace")
            .child(text(size)),
    )
}

pub(super) fn crop_bar(cropper: &Cropper) -> Div {
    let cropping = cropper.on;
    let cropper = cropper.clone();
    div().flex_none().w_full().child(show(
        move || cropping.get(),
        move || {
            div()
                .flex()
                .flex_col()
                .w_full()
                .child(strip(39.0).justify_center().child(shapes(&cropper)))
                .child(rule())
        },
    ))
}
