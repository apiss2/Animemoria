use std::io::Cursor;
use std::thread;
use std::time::{Duration, Instant};

use animemoria_ipc::{
    Connection, Endpoint, IpcError, MAX_MESSAGE_BYTES, Message, PlaybackReport, ResidentState,
    Screen, Server, VideoBox, read_message, write_message,
};
use std::ffi::OsString;

fn messages() -> Vec<Message> {
    vec![
        Message::ShowEditor { capture: Some(3) },
        Message::ShowEditor { capture: None },
        Message::SettingsChanged,
        Message::State(ResidentState {
            replaying: true,
            recording_seconds: Some(12),
            locked_window: Some("作品 第1話".into()),
            problem: None,
        }),
        Message::Playback(PlaybackReport {
            window_title: "player".into(),
            playing: false,
            position_seconds: Some(61.5),
            video: Some(VideoBox {
                left: 1.0,
                top: 2.0,
                width: 640.0,
                height: 360.0,
                inner_width: 800.0,
                inner_height: 600.0,
                device_pixel_ratio: 1.5,
                video_width: 1920,
                video_height: 1080,
            }),
            service: Some("danime".into()),
            work_title: Some("作品".into()),
            episode: Some("第1話".into()),
            confidence: Some(0.95),
        }),
        Message::Accepted,
        Message::Rejected {
            reason: "busy".into(),
        },
    ]
}

fn framed(body: &[u8]) -> Cursor<Vec<u8>> {
    Cursor::new([&(body.len() as u32).to_le_bytes()[..], body].concat())
}

#[test]
fn carries_every_message_in_order() {
    let mut bytes = Vec::new();
    for message in messages() {
        write_message(&mut bytes, &message).unwrap();
    }
    let mut input = Cursor::new(bytes);
    for message in messages() {
        assert_eq!(read_message(&mut input).unwrap(), Some(message));
    }
    assert_eq!(read_message(&mut input).unwrap(), None);
}

#[test]
fn rejects_damaged_or_foreign_frames() {
    let read = |mut input: Cursor<Vec<u8>>| read_message(&mut input);
    let truncated_header = Cursor::new(vec![1, 0]);
    assert!(matches!(read(truncated_header), Err(IpcError::Truncated)));
    let truncated_body = Cursor::new(vec![9, 0, 0, 0, b'{']);
    assert!(matches!(read(truncated_body), Err(IpcError::Truncated)));
    let huge = Cursor::new(u32::MAX.to_le_bytes().to_vec());
    assert!(matches!(read(huge), Err(IpcError::TooLarge(_))));
    assert!(matches!(read(framed(b"nope")), Err(IpcError::Invalid(_))));
    let unknown = framed(br#"{"version":3,"body":{"type":"reboot"}}"#);
    assert!(matches!(read(unknown), Err(IpcError::Invalid(_))));
    let newer = framed(br#"{"version":4,"body":{"type":"reboot"}}"#);
    assert!(matches!(read(newer), Err(IpcError::Version(4))));
}

#[test]
fn refuses_to_send_an_oversized_message() {
    let message = Message::Rejected {
        reason: "x".repeat(MAX_MESSAGE_BYTES),
    };
    let mut bytes = Vec::new();
    let result = write_message(&mut bytes, &message);
    assert!(matches!(result, Err(IpcError::TooLarge(_))));
    assert!(bytes.is_empty());
}

#[test]
fn serves_one_listener_per_endpoint() {
    let endpoint = Endpoint::new(&format!("animemoria-test-{}", std::process::id()));
    assert!(Connection::open(&endpoint).is_err());
    let server = Server::bind(&endpoint).unwrap();
    assert!(matches!(
        Server::bind(&endpoint),
        Err(IpcError::AlreadyRunning)
    ));
    let serving = thread::spawn(move || {
        let mut client = server.accept().unwrap();
        let received = client.receive().unwrap().unwrap();
        client.send(&Message::Accepted).unwrap();
        assert_eq!(client.receive().unwrap(), None);
        received
    });
    let mut client = Connection::open(&endpoint).unwrap();
    client.send(&Message::SettingsChanged).unwrap();
    assert_eq!(client.receive().unwrap(), Some(Message::Accepted));
    drop(client);
    assert_eq!(serving.join().unwrap(), Message::SettingsChanged);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Server::bind(&endpoint).is_err() {
        assert!(Instant::now() < deadline, "endpoint was not released");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn names_the_endpoint_after_the_user() {
    assert_eq!(Endpoint::for_current_user(), Endpoint::for_current_user());
    assert_ne!(Endpoint::for_current_user(), Endpoint::new("animemoria-"));
}

#[cfg(unix)]
#[test]
fn keeps_the_socket_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;

    let name = format!("animemoria-mode-{}", std::process::id());
    let _server = Server::bind(&Endpoint::new(&name)).unwrap();
    let path = std::env::temp_dir().join(format!("{name}.sock"));
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn replaces_a_socket_left_behind_by_a_dead_listener() {
    let name = format!("animemoria-stale-{}", std::process::id());
    let path = std::env::temp_dir().join(format!("{name}.sock"));
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    assert!(path.exists());
    assert!(Server::bind(&Endpoint::new(&name)).is_ok());
}

#[test]
fn screens_survive_the_command_line() {
    for screen in [
        Screen::Settings,
        Screen::Capture(7),
        Screen::File("clips/a.mp4".into()),
    ] {
        assert_eq!(Screen::parse(screen.arguments()), Some(screen));
    }
    assert_eq!(Screen::parse(Vec::new()), Some(Screen::Settings));
    for wrong in [vec!["--edit"], vec!["--other"], vec!["--settings", "x"]] {
        assert_eq!(Screen::parse(wrong.into_iter().map(OsString::from)), None);
    }
}
