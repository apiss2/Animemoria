mod canvas;
mod editor;
mod pan;
mod settings;
mod video;

use animemoria_ipc::Screen;
use animemoria_ui::Client;
use anti_webui::prelude::*;

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn column() -> Div {
    div().w_full().flex().flex_col().gap(10.0_f32)
}

fn floating() -> Div {
    div()
        .flex()
        .gap(8.0_f32)
        .p(8.0_f32)
        .rounded(10.0_f32)
        .bg(rgba(0xf5f6_f8d9))
        .pointer_events_auto()
}

fn toolbar() -> Div {
    floating().flex_row().items_center()
}

fn layer() -> Div {
    div().absolute().inset(0.0_f32).pointer_events_none()
}

fn anchored() -> Div {
    div().absolute().flex().pointer_events_none()
}

fn toggle(
    label: &'static str,
    marked: impl Fn() -> bool + 'static,
    pressed: impl Fn() + Clone + 'static,
) -> Div {
    div().child(for_each(
        move || vec![marked()],
        |marked| *marked,
        move |marked| {
            let pressed = pressed.clone();
            let press = move |_: &PointerEvent| pressed();
            if marked {
                primary_button(label).on_click(press)
            } else {
                button(label).on_click(press)
            }
        },
    ))
}

pub fn size(screen: &Screen) -> (i32, i32) {
    match screen {
        Screen::Settings => (440, 320),
        Screen::Capture(_) | Screen::File(_) => (960, 600),
    }
}

pub fn root(client: Client, screen: Screen) -> Div {
    match screen {
        Screen::Settings => settings::settings(client),
        Screen::Capture(id) => editor::capture(client, id),
        Screen::File(path) => editor::file(client, path),
    }
}
