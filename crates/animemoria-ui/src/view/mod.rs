mod canvas;
mod editor;
mod pan;
mod settings;

use animemoria_ipc::Screen;
use animemoria_ui::Client;
use anti_webui::prelude::*;

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn column() -> Div {
    div().w_full().flex().flex_col().gap(10.0_f32)
}

fn page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .p(16.0_f32)
        .h_full()
        .overflow_y_scroll()
}

pub fn size(screen: &Screen) -> (i32, i32) {
    match screen {
        Screen::Settings => (520, 620),
        Screen::Capture(_) | Screen::File(_) => (860, 860),
    }
}

pub fn root(client: Client, screen: Screen) -> Div {
    match screen {
        Screen::Settings => settings::settings(client),
        Screen::Capture(id) => editor::capture(client, id),
        Screen::File(path) => editor::file(client, path),
    }
}
