#![cfg_attr(windows, windows_subsystem = "windows")]

mod view;

use animemoria_ipc::Endpoint;
use animemoria_ui::Client;
use anti_webui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(Endpoint::for_current_user());
    App::new()
        .title("Animemoria 設定")
        .size(720, 820)
        .run(move || view::root(client.clone()))
}
