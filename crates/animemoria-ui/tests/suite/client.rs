use std::thread;

use animemoria_core::Settings;
use animemoria_ipc::{Endpoint, Message, Server};
use animemoria_ui::{Client, ClientError, Form};

fn answering(name: &str, answers: Vec<Message>) -> Client {
    let endpoint = Endpoint::new(&format!("animemoria-ui-{name}-{}", std::process::id()));
    let server = Server::bind(&endpoint).unwrap();
    thread::spawn(move || {
        for answer in answers {
            let mut connection = server.accept().unwrap();
            connection.receive().unwrap();
            connection.send(&answer).unwrap();
            connection.receive().ok();
        }
    });
    Client::new(endpoint)
}

#[test]
fn reads_and_updates_the_resident_program() {
    let toml = Settings::default().to_toml().unwrap();
    let client = answering(
        "ok",
        vec![Message::CurrentSettings { toml }, Message::Accepted],
    );
    assert_eq!(client.settings().unwrap(), Settings::default());
    client.update(&Settings::default()).unwrap();
}

#[test]
fn asks_for_a_capture_to_be_forgotten() {
    let client = answering("forget", vec![Message::Accepted, Message::SettingsChanged]);
    client.delete_capture(3).unwrap();
    assert!(matches!(
        client.delete_capture(3),
        Err(ClientError::Unexpected)
    ));
}

#[test]
fn reports_refusals_and_unexpected_answers() {
    let refused = Message::Rejected {
        reason: "使用中".into(),
    };
    let client = answering(
        "bad",
        vec![
            refused,
            Message::Accepted,
            Message::Accepted,
            Message::SettingsChanged,
        ],
    );
    let result = client.update(&Settings::default());
    assert_eq!(result.unwrap_err().to_string(), "使用中");
    assert!(matches!(client.settings(), Err(ClientError::Unexpected)));
    assert!(matches!(client.tools(), Err(ClientError::Unexpected)));
    let result = client.update(&Settings::default());
    assert!(matches!(result, Err(ClientError::Unexpected)));
}

#[test]
fn reports_a_resident_program_that_is_not_running() {
    let client = Client::new(Endpoint::new("animemoria-ui-nobody"));
    assert!(matches!(client.settings(), Err(ClientError::Connection(_))));
}

#[test]
fn commits_only_a_form_that_changes_the_settings() {
    let toml = Settings::default().to_toml().unwrap();
    let current = || Message::CurrentSettings { toml: toml.clone() };
    let client = answering(
        "commit",
        vec![
            current(),
            current(),
            Message::Accepted,
            current(),
            Message::Rejected {
                reason: "使用中".into(),
            },
            current(),
        ],
    );
    let untouched = Form::new(&Settings::default());
    assert_eq!(client.commit(&untouched), Ok(None));
    let edited = Form {
        bitrate_mbps: 24,
        ..untouched.clone()
    };
    assert_eq!(client.commit(&edited).unwrap().unwrap().bitrate_mbps, 24);
    assert_eq!(client.commit(&edited), Err("使用中".to_owned()));
    let emptied = Form {
        save_root: " ".into(),
        ..untouched
    };
    assert_eq!(client.commit(&emptied), Err("保存先が空です".to_owned()));
}

#[test]
fn holds_the_shortcuts() {
    let client = answering("hold", vec![Message::Accepted, Message::SettingsChanged]);
    client.hold_shortcuts(true).unwrap();
    assert!(matches!(
        client.hold_shortcuts(false),
        Err(ClientError::Unexpected)
    ));
}
