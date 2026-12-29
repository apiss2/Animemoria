use std::env::consts::EXE_SUFFIX;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use animemoria_daemon::{Ui, UiProcess};
use animemoria_ipc::{Connection, Endpoint, Screen, Server};

const STAND_IN: &str = "standin";
const PATIENCE: Duration = Duration::from_secs(60);

fn main() {
    let program = std::env::current_exe().unwrap();
    if program.file_stem().is_some_and(|stem| stem == STAND_IN) {
        stand_in(&program);
    } else {
        starts_the_settings_program_once_while_it_runs(&program);
    }
}

fn endpoint(program: &Path) -> Endpoint {
    let directory = program.parent().and_then(Path::file_name).unwrap();
    Endpoint::new(&directory.to_string_lossy())
}

fn stand_in(program: &Path) {
    let mut connection = Connection::open(&endpoint(program)).unwrap();
    connection.receive().ok();
}

fn starts_the_settings_program_once_while_it_runs(program: &Path) {
    let mut missing = UiProcess::new("animemoria-no-such-program".into());
    assert!(missing.open(&Screen::Settings).is_err());
    assert!(missing.process_ids().is_empty());

    let home = tempfile::Builder::new()
        .prefix("animemoria-ui-")
        .tempdir()
        .unwrap();
    let copy = home.path().join(format!("{STAND_IN}{EXE_SUFFIX}"));
    std::fs::copy(program, &copy).unwrap();
    let server = Server::bind(&endpoint(&copy)).unwrap();
    let mut ui = UiProcess::new(copy.clone());

    ui.open(&Screen::Settings).unwrap();
    let first = ui.process_ids();
    assert_eq!(first.len(), 1);
    let running = server.accept().unwrap();
    ui.open(&Screen::Settings).unwrap();
    assert_eq!(ui.process_ids(), first);

    ui.open(&Screen::Capture(3)).unwrap();
    assert_eq!(ui.process_ids().len(), 2);
    let editing = server.accept().unwrap();

    drop(running);
    let deadline = Instant::now() + PATIENCE;
    while ui.process_ids().contains(&first[0]) {
        assert!(Instant::now() < deadline, "the program did not finish");
        thread::sleep(Duration::from_millis(10));
    }
    ui.open(&Screen::Settings).unwrap();
    assert_eq!(ui.process_ids().len(), 2);
    drop(editing);
    drop(server.accept().unwrap());
    while std::fs::remove_file(&copy).is_err() {
        assert!(Instant::now() < deadline, "the program did not exit");
        thread::sleep(Duration::from_millis(10));
    }
}
