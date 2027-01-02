use animemoria_ui::{Document, Still, output_path};
use anti_webui::prelude::*;

use super::chrome::{group, main_tool, separator, stage, status, tool, top_bar};
use super::crop_bar::{Cropper, crop_bar, crop_button, picture_area};
use super::editor::{
    Finished, Preview, Workspace, after_saving, bin_button, copy, in_background, show_picture,
    source_of,
};
use super::icons;

fn still_of(workspace: &Workspace) -> Option<Still> {
    match workspace.document.get_untracked() {
        Some(Document::Still(still)) => Some(still),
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

fn step(workspace: &Workspace, preview: Preview, by: isize) {
    workspace.document.update(|document| {
        if let Some(Document::Still(still)) = document {
            still.step(by);
        }
    });
    show_still(workspace, preview);
}

fn save_still(workspace: &Workspace, copy_only: bool) {
    let Some(still) = still_of(workspace) else {
        return;
    };
    let client = workspace.client.clone();
    let name = output_path(&workspace.source.get_untracked(), "png");
    let source = source_of(workspace);
    let reservation = workspace.reservation.clone();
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
            return Ok(Finished::open("コピーしました"));
        }
        client
            .add_capture("screenshot", &name, source.origin)
            .map_err(|e| e.to_string())?;
        after_saving(&client, &reservation, &source, &name, "保存しました")
    });
}

fn frames(workspace: Workspace, preview: Preview) -> Div {
    let document = workspace.document;
    let (back, forward) = (workspace.clone(), workspace);
    group()
        .child(tool(icons::previous(), "前のコマ", move || {
            step(&back, preview, -1);
        }))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(72.0_f32)
                .font_family("monospace")
                .child(text(move || match document.get() {
                    Some(Document::Still(still)) => {
                        format!("{} / {}", still.index() + 1, still.count())
                    }
                    _ => String::new(),
                })),
        )
        .child(tool(icons::next(), "次のコマ", move || {
            step(&forward, preview, 1);
        }))
        .child(separator())
}

pub(super) fn screen(workspace: Workspace, preview: Preview, count: usize) -> Div {
    show_still(&workspace, preview);
    let (saving, copying) = (workspace.clone(), workspace.clone());
    let actions = group().child(main_tool(icons::save(), "保存", move || {
        save_still(&saving, false);
    }));
    let cropper = Cropper::of_document(&workspace);
    let crop = crop_button(&cropper, || {});
    let middle = if count > 1 {
        group()
            .child(frames(workspace.clone(), preview))
            .child(crop)
    } else {
        group().child(crop)
    }
    .child(separator())
    .child(tool(icons::copy(), "コピー", move || {
        save_still(&copying, true);
    }))
    .child(bin_button(&workspace));
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(top_bar(status(workspace.message), middle, actions))
        .child(crop_bar(&cropper))
        .child(stage(picture_area(cropper, preview)))
}

pub(super) fn pressed(workspace: &Workspace, preview: Preview, event: &KeyboardEvent) {
    let by = match event.key {
        Key::Named(NamedKey::ArrowLeft) => -1,
        Key::Named(NamedKey::ArrowRight) => 1,
        _ => return,
    };
    if still_of(workspace).is_some() {
        step(workspace, preview, by);
    }
}
