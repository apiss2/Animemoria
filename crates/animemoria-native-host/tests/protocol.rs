use std::thread::{self, JoinHandle};

use animemoria_ipc::{Endpoint, Message, Server};
use animemoria_native_host::{MAX_MESSAGE_BYTES, MessageError, read_message, relay, write_message};
use serde_json::{Value, json};

fn framed(body: &[u8]) -> Vec<u8> {
    let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes
}

fn read(bytes: &[u8]) -> Result<Option<Value>, MessageError> {
    read_message(&mut &bytes[..])
}

fn playback(playing: bool) -> Value {
    json!({
        "type": "playback",
        "tabTitle": "作品 第1話",
        "playing": playing,
        "position": 12.5,
        "service": "danime",
        "workTitle": "作品",
        "episode": "第1話",
        "confidence": 0.95,
        "video": {
            "left": 0, "top": 10, "width": 640, "height": 360,
            "innerWidth": 640, "innerHeight": 380, "devicePixelRatio": 1.5,
            "videoWidth": 1920, "videoHeight": 1080
        }
    })
}

fn stream(messages: &[Value]) -> Vec<u8> {
    messages
        .iter()
        .flat_map(|message| framed(message.to_string().as_bytes()))
        .collect()
}

fn replies(bytes: &[u8]) -> Vec<Value> {
    let mut rest = bytes;
    std::iter::from_fn(|| read_message(&mut rest).unwrap()).collect()
}

fn resident(server: Server, answers: Vec<Message>) -> JoinHandle<Vec<Message>> {
    thread::spawn(move || {
        let mut connection = server.accept().unwrap();
        answers
            .into_iter()
            .map(|answer| {
                let request = connection.receive().unwrap().unwrap();
                connection.send(&answer).unwrap();
                request
            })
            .collect()
    })
}

fn endpoint(name: &str) -> Endpoint {
    Endpoint::new(&format!("animemoria-host-{name}-{}", std::process::id()))
}

#[test]
fn relays_what_the_extension_reports_and_returns_the_answer() {
    let endpoint = endpoint("relay");
    let rejected = Message::Rejected {
        reason: "busy".into(),
    };
    let served = resident(
        Server::bind(&endpoint).unwrap(),
        vec![Message::Accepted, rejected],
    );
    let input = stream(&[playback(true), json!({"type": "reboot"}), playback(false)]);
    let mut output = Vec::new();
    relay(&mut &input[..], &mut output, endpoint).unwrap();

    let answers = replies(&output);
    assert_eq!(answers[0], json!({"ok": true}));
    assert_eq!(answers[1]["ok"], false);
    assert_eq!(answers[2], json!({"ok": false, "error": "busy"}));
    let received = served.join().unwrap();
    let Message::Playback(report) = &received[0] else {
        panic!("a playback report is expected");
    };
    assert_eq!(report.window_title, "作品 第1話");
    assert_eq!(report.work_title.as_deref(), Some("作品"));
    assert_eq!(report.video.unwrap().device_pixel_ratio, 1.5);
    assert!(report.playing);
}

#[test]
fn answers_with_an_error_while_the_resident_is_not_running() {
    let input = stream(&[playback(true), playback(true)]);
    let mut output = Vec::new();
    relay(&mut &input[..], &mut output, endpoint("absent")).unwrap();
    let answers = replies(&output);
    assert_eq!(answers.len(), 2);
    assert!(answers.iter().all(|answer| answer["ok"] == false));
}

#[test]
fn ends_when_a_running_resident_drops_the_connection() {
    let endpoint = endpoint("dropped");
    let server = Server::bind(&endpoint).unwrap();
    let served = thread::spawn(move || drop(server.accept().unwrap()));
    let input = stream(&[playback(true), playback(false)]);
    let mut rest = &input[..];
    let mut output = Vec::new();
    relay(&mut rest, &mut output, endpoint).unwrap();
    served.join().unwrap();
    assert!(output.is_empty());
    assert!(!rest.is_empty());
}

#[test]
fn malformed_streams_are_rejected() {
    assert!(matches!(read(b""), Ok(None)));
    assert!(matches!(read(b"\x01\x00"), Err(MessageError::Truncated)));
    assert!(matches!(
        read(b"\x05\x00\x00\x00{}"),
        Err(MessageError::Truncated)
    ));
    assert!(matches!(read(&framed(b"{")), Err(MessageError::Invalid(_))));
    let oversized = (MAX_MESSAGE_BYTES as u32 + 1).to_le_bytes();
    assert!(matches!(read(&oversized), Err(MessageError::TooLarge(_))));
}

#[test]
fn size_limit_is_inclusive() {
    let exact = json!("a".repeat(MAX_MESSAGE_BYTES - 2));
    let mut bytes = Vec::new();
    write_message(&mut bytes, &exact).unwrap();
    assert_eq!(read(&bytes).unwrap(), Some(exact));
    let over = json!("a".repeat(MAX_MESSAGE_BYTES - 1));
    assert!(matches!(
        write_message(&mut Vec::new(), &over),
        Err(MessageError::TooLarge(_))
    ));
}
