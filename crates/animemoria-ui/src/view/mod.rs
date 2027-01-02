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
use animemoria_ui::{Client, Reservation, apply_appearance, sync_title_bar};
use anti_webui::prelude::*;

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn anchored() -> Div {
    div().absolute().flex().pointer_events_none()
}

pub fn size(screen: &Screen) -> (i32, i32) {
    match screen {
        Screen::Settings => (480, 618),
        Screen::Capture(_) | Screen::File(_) => (960, 600),
    }
}

pub use editor::bin;

pub fn root(client: Client, screen: Screen, reservation: Reservation) -> Div {
    let appearance = client
        .settings()
        .map(|settings| settings.theme)
        .unwrap_or_default();
    apply_appearance(appearance);
    ui_channel(move |()| sync_title_bar(appearance)).send(());
    page().child(match screen {
        Screen::Settings => settings::settings(client),
        Screen::Capture(id) => editor::capture(client, reservation, id),
        Screen::File(path) => editor::file(client, reservation, path),
    })
}
