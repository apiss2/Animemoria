#![cfg_attr(windows, windows_subsystem = "windows")]

mod view;

use animemoria_ipc::{Endpoint, Screen};
use animemoria_ui::Client;
use anti_webui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let screen = Screen::parse(std::env::args_os().skip(1)).ok_or("unknown arguments")?;
    let client = Client::new(Endpoint::for_current_user());
    let (width, height) = view::size(&screen);
    App::new()
        .title("Animemoria")
        .size(width, height)
        .run(move || view::root(client.clone(), screen))
}
