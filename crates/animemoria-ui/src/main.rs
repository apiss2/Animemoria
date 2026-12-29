#![cfg_attr(windows, windows_subsystem = "windows")]

mod view;

use animemoria_ipc::Endpoint;
use animemoria_ui::Client;
use anti_webui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(Endpoint::for_current_user());
    let capture = requested(std::env::args().skip(1));
    App::new()
        .title("Animemoria")
        .size(860, 900)
        .run(move || view::root(client.clone(), capture))
}

fn requested(mut arguments: impl Iterator<Item = String>) -> Option<i64> {
    arguments.find(|a| a == "--capture")?;
    arguments.next()?.parse().ok()
}
