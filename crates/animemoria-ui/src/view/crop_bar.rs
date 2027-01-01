use animemoria_ui::{Crop, CropDrag, Document, Grip, Shape};
use anti_webui::prelude::*;

use super::canvas::canvas;
use super::chrome::{choice, group, rule, selectable, separator, strip};
use super::editor::{Preview, Workspace};
use super::icons;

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

fn pixel_ratio() -> f64 {
    f64::from(window_scale().0) / 120.0
}

fn cursor(grip: Option<Grip>) -> CursorIcon {
    match grip {
        Some(Grip::Corner { .. }) => CursorIcon::Crosshair,
        Some(Grip::Left | Grip::Right) => CursorIcon::EwResize,
        Some(Grip::Top | Grip::Bottom) => CursorIcon::NsResize,
        Some(Grip::Move) => CursorIcon::Grab,
        None => CursorIcon::Default,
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

pub(super) fn picture_area(workspace: Workspace, preview: Preview) -> Div {
    let held = signal(None);
    let hovered = signal(None);
    let pointed = workspace.clone();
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
                .dyn_style(move |style| {
                    let grip = hovered.get().filter(|_| cropping.get());
                    style.cursor(cursor(grip))
                })
                .on_pointer_move(move |event| {
                    let area = (f64::from(event.rect.width), f64::from(event.rect.height));
                    let at = (f64::from(event.local.x), f64::from(event.local.y));
                    let grip = pointed
                        .document
                        .get_untracked()
                        .and_then(|d| CropDrag::hover(crop_of(&d), area, at, pixel_ratio()));
                    hovered.set(grip);
                })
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
