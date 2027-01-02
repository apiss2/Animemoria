use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use animemoria_core::Settings;
use animemoria_ipc::{Endpoint, Message, Server};
use animemoria_ui::{Client, Reservation, Source, SourceError};

fn resident(name: &str, replacing: bool) -> (Client, Receiver<Message>) {
    let endpoint = Endpoint::new(&format!("animemoria-ui-{name}-{}", std::process::id()));
    let server = Server::bind(&endpoint).unwrap();
    let (heard, requests) = channel();
    let settings = Settings {
        delete_source_on_save: replacing,
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    thread::spawn(move || {
        loop {
            let mut connection = server.accept().unwrap();
            let request = connection.receive().unwrap().unwrap();
            let answer = match request {
                Message::GetSettings => Message::CurrentSettings { toml: toml.clone() },
                _ => {
                    heard.send(request).unwrap();
                    Message::Accepted
                }
            };
            connection.send(&answer).unwrap();
            connection.receive().ok();
        }
    });
    (Client::new(endpoint), requests)
}

fn files(directory: &Path) -> (PathBuf, PathBuf) {
    let (source, saved) = (directory.join("shot.png"), directory.join("shot-edit.png"));
    std::fs::write(&source, b"source").unwrap();
    std::fs::write(&saved, b"saved").unwrap();
    (source, saved)
}

fn remove(path: &Path) -> Result<(), trash::Error> {
    std::fs::remove_file(path).unwrap();
    Ok(())
}

#[test]
fn a_saved_edit_replaces_its_source_only_when_asked_to() {
    let directory = tempfile::tempdir().unwrap();
    let (path, saved) = files(directory.path());
    let source = Source {
        path: path.clone(),
        origin: Some(4),
    };
    let (keeping, _requests) = resident("keeping", false);
    assert!(!source.replaced_by(&keeping, &saved).unwrap());

    let (replacing, _requests) = resident("replacing", true);
    let unknown = Source {
        origin: None,
        ..source.clone()
    };
    let missing = directory.path().join("missing.png");
    assert!(!unknown.replaced_by(&replacing, &saved).unwrap());
    assert!(!source.replaced_by(&replacing, &path).unwrap());
    assert!(!source.replaced_by(&replacing, &missing).unwrap());
    assert!(source.replaced_by(&replacing, &saved).unwrap());
}

#[test]
fn a_replaced_source_stays_until_the_reservation_is_carried_out() {
    let directory = tempfile::tempdir().unwrap();
    let (path, saved) = files(directory.path());
    let source = Source {
        path: path.clone(),
        origin: Some(4),
    };
    let (client, requests) = resident("later", true);
    let reservation = Reservation::default();
    reservation.discard(&client, remove).unwrap();
    reservation.saved(&client, &source, &saved).unwrap();
    reservation.saved(&client, &source, &saved).unwrap();
    assert!(path.exists());
    assert!(requests.try_recv().is_err());

    reservation.opening(&client, &path, remove).unwrap();
    assert!(path.exists());
    reservation.opening(&client, &saved, remove).unwrap();
    assert!(!path.exists());
    assert_eq!(requests.recv().unwrap(), Message::DeleteCapture { id: 4 });
    reservation.discard(&client, remove).unwrap();
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_cancelled_or_unasked_replacement_bins_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let (path, saved) = files(directory.path());
    let source = Source {
        path: path.clone(),
        origin: Some(4),
    };
    let (replacing, _requests) = resident("cancelled", true);
    let reservation = Reservation::default();
    reservation.saved(&replacing, &source, &saved).unwrap();
    reservation.clone().cancel();
    reservation.discard(&replacing, remove).unwrap();

    let (keeping, _requests) = resident("unasked", false);
    reservation.saved(&keeping, &source, &saved).unwrap();
    reservation.discard(&keeping, remove).unwrap();
    assert!(path.exists());
}

#[test]
fn a_source_that_is_already_gone_is_not_binned_again() {
    let directory = tempfile::tempdir().unwrap();
    let (path, saved) = files(directory.path());
    let source = Source {
        path: path.clone(),
        origin: Some(4),
    };
    let (client, requests) = resident("gone", true);
    let reservation = Reservation::default();
    reservation.saved(&client, &source, &saved).unwrap();
    std::fs::remove_file(&path).unwrap();
    reservation.discard(&client, remove).unwrap();
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_file_that_cannot_be_binned_stays_in_the_history() {
    let directory = tempfile::tempdir().unwrap();
    let (path, _) = files(directory.path());
    let source = Source {
        path,
        origin: Some(2),
    };
    let (client, requests) = resident("stuck", true);
    let refused = source.discard(&client, |_| {
        Err(trash::Error::Unknown {
            description: "in use".into(),
        })
    });
    assert!(matches!(refused, Err(SourceError::Bin(_))));
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_file_outside_the_history_is_binned_without_asking_the_resident_program() {
    let directory = tempfile::tempdir().unwrap();
    let (path, _) = files(directory.path());
    let source = Source {
        path: path.clone(),
        origin: None,
    };
    let nobody = Client::new(Endpoint::new("animemoria-ui-absent"));
    source.discard(&nobody, remove).unwrap();
    assert!(!path.exists());
}
