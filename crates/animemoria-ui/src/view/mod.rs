mod canvas;
mod chrome;
mod crop_bar;
mod editor;
mod icons;
mod pan;
mod settings;
mod still;
mod video;

use animemoria_ipc::Screen;
use animemoria_ui::{Client, apply_appearance, sync_title_bar};
use anti_webui::prelude::*;

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn column() -> Div {
    div().w_full().flex().flex_col().gap(10.0_f32)
}

fn anchored() -> Div {
    div().absolute().flex().pointer_events_none()
}

pub fn size(screen: &Screen) -> (i32, i32) {
    match screen {
        Screen::Settings => (440, 456),
        Screen::Capture(_) | Screen::File(_) => (960, 600),
    }
}

pub fn root(client: Client, screen: Screen) -> Div {
    let appearance = client
        .settings()
        .map(|settings| settings.theme)
        .unwrap_or_default();
    apply_appearance(appearance);
    ui_channel(move |()| sync_title_bar(appearance)).send(());
    page().child(match screen {
        Screen::Settings => settings::settings(client),
        Screen::Capture(id) => editor::capture(client, id),
        Screen::File(path) => editor::file(client, path),
    })
}
