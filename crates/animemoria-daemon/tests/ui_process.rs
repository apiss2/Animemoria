use std::env::consts::EXE_SUFFIX;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use animemoria_daemon::{Ui, UiProcess};
use animemoria_ipc::{Connection, Endpoint, Server};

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
    assert!(missing.open(None).is_err());
    assert_eq!(missing.process_id(), None);

    let home = tempfile::Builder::new()
        .prefix("animemoria-ui-")
        .tempdir()
        .unwrap();
    let copy = home.path().join(format!("{STAND_IN}{EXE_SUFFIX}"));
    std::fs::copy(program, &copy).unwrap();
    let server = Server::bind(&endpoint(&copy)).unwrap();
    let mut ui = UiProcess::new(copy);

    ui.open(Some(3)).unwrap();
    let first = ui.process_id();
    assert!(first.is_some());
    let running = server.accept().unwrap();
    ui.open(None).unwrap();
    assert_eq!(ui.process_id(), first);

    drop(running);
    let deadline = Instant::now() + PATIENCE;
    while ui.process_id() == first {
        assert!(
            Instant::now() < deadline,
            "the finished program was not replaced"
        );
        thread::sleep(Duration::from_millis(10));
        ui.open(None).unwrap();
    }
    drop(server.accept().unwrap());
    let copy = home.path().join(format!("{STAND_IN}{EXE_SUFFIX}"));
    while std::fs::remove_file(&copy).is_err() {
        assert!(Instant::now() < deadline, "the program did not exit");
        thread::sleep(Duration::from_millis(10));
    }
}
