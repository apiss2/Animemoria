use std::thread;

use animemoria_core::Settings;
use animemoria_ipc::{BookmarkSummary, Endpoint, Message, ResidentState, Server};
use animemoria_ui::{Client, ClientError};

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
    let state = ResidentState {
        replaying: true,
        recording_seconds: None,
        locked_window: None,
        problem: None,
    };
    let toml = Settings::default().to_toml().unwrap();
    let client = answering(
        "ok",
        vec![
            Message::CurrentSettings { toml },
            Message::State(state.clone()),
            Message::Accepted,
        ],
    );
    assert_eq!(client.settings().unwrap(), Settings::default());
    assert_eq!(client.state().unwrap(), state);
    client.update(&Settings::default()).unwrap();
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
    assert!(matches!(client.state(), Err(ClientError::Unexpected)));
    let result = client.update(&Settings::default());
    assert!(matches!(result, Err(ClientError::Unexpected)));
}

#[test]
fn reports_a_resident_program_that_is_not_running() {
    let client = Client::new(Endpoint::new("animemoria-ui-nobody"));
    assert!(matches!(client.settings(), Err(ClientError::Connection(_))));
}

#[test]
fn manages_bookmarks_in_the_resident_program() {
    let bookmark = BookmarkSummary {
        id: 2,
        title: "作品".into(),
        episode: None,
        position_seconds: None,
        url: None,
        memo: "メモ".into(),
        created_unix_ms: 1,
    };
    let listed = Message::Bookmarks {
        bookmarks: vec![bookmark.clone()],
    };
    let client = answering(
        "marks",
        vec![
            listed,
            Message::Accepted,
            Message::Accepted,
            Message::SettingsChanged,
        ],
    );
    assert_eq!(client.bookmarks().unwrap(), [bookmark]);
    client.set_memo(2, "新しい").unwrap();
    client.delete_bookmark(2).unwrap();
    let result = client.delete_bookmark(2);
    assert!(matches!(result, Err(ClientError::Unexpected)));
}
