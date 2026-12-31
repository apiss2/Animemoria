use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

use animemoria_core::{CaptureKind, TelemetryEvent, Viewing, Work};
use animemoria_daemon::{Sent, Telemetry, TelemetryError};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

use super::*;

struct Request {
    line: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn serve_once(status: &'static str) -> (String, JoinHandle<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let read_line = |reader: &mut BufReader<_>| {
            let mut line = String::new();
            BufRead::read_line(reader, &mut line).unwrap();
            line.trim_end().to_owned()
        };
        let line = read_line(&mut reader);
        let mut headers = BTreeMap::new();
        while let Some((name, value)) = read_line(&mut reader).split_once(": ") {
            headers.insert(name.to_lowercase(), value.to_owned());
        }
        let length = headers
            .get("content-length")
            .map_or(0, |length| length.parse().unwrap());
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        reader.get_mut().write_all(answer.as_bytes()).unwrap();
        Request {
            line,
            headers,
            body,
        }
    });
    (endpoint, server)
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

fn signed(request: &Request, method: &str) -> bool {
    let header = |name: &str| request.headers[name].as_str();
    let digest: String = Sha256::digest(&request.body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let timestamp = header("x-animemoria-timestamp");
    let message = format!("{method}\n/v1/events\n{timestamp}\n{digest}");
    let public = bytes(header("x-animemoria-pubkey")).try_into().unwrap();
    let signature = Signature::from_slice(&bytes(header("x-animemoria-signature"))).unwrap();
    VerifyingKey::from_bytes(&public)
        .unwrap()
        .verify(message.as_bytes(), &signature)
        .is_ok()
}

fn configure(layout: &Layout, enabled: bool, endpoint: Option<&str>) {
    let settings = Settings {
        telemetry_enabled: enabled,
        telemetry_endpoint: endpoint.map(str::to_owned),
        ..Settings::default()
    };
    layout.create().unwrap();
    settings.save(&layout.settings).unwrap();
}

fn viewing() -> Viewing {
    Viewing {
        work: Work::from_extension(Some("作品"), Some("#3"), Some(0.95)),
        position_seconds: Some(33.0),
        service: Some("danime".into()),
    }
}

fn queue(layout: &Layout, count: usize) {
    let history = History::open(&layout.history).unwrap();
    let now = Local::now().timestamp_millis();
    let event = TelemetryEvent::from_capture(CaptureKind::Screenshot, &viewing(), now).unwrap();
    for _ in 0..count {
        history.queue_telemetry(&event, now).unwrap();
    }
}

fn queued(layout: &Layout) -> Vec<TelemetryEvent> {
    let history = History::open(&layout.history).unwrap();
    let rows = history
        .queued_telemetry(1000, Local::now().timestamp_millis())
        .unwrap();
    rows.into_iter().map(|(_, event)| event).collect()
}

fn folder() -> (tempfile::TempDir, Layout) {
    let home = tempfile::tempdir().unwrap();
    let at = |name: &str| home.path().join(name);
    let layout = Layout::new(&at("config"), &at("data"), &at("pictures"));
    (home, layout)
}

#[test]
fn queued_events_are_sent_in_signed_batches_and_then_forgotten() {
    let (_home, layout) = folder();
    let (endpoint, server) = serve_once("202 Accepted");
    configure(&layout, true, Some(&endpoint));
    queue(&layout, 51);
    let telemetry = Telemetry::new(layout.clone(), None);
    assert_eq!(telemetry.send().unwrap(), Sent::Part);
    let request = server.join().unwrap();
    assert_eq!(request.line, "POST /v1/events HTTP/1.1");
    assert!(signed(&request, "POST"));
    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(body["events"].as_array().unwrap().len(), 50);
    assert_eq!(queued(&layout).len(), 1);
}

#[test]
fn a_failed_delivery_keeps_the_events() {
    let (_home, layout) = folder();
    let (endpoint, server) = serve_once("503 Service Unavailable");
    configure(&layout, true, None);
    queue(&layout, 1);
    let telemetry = Telemetry::new(layout.clone(), Some(&endpoint));
    assert!(matches!(
        telemetry.send(),
        Err(TelemetryError::Refused(503))
    ));
    server.join().unwrap();
    assert!(matches!(
        telemetry.send(),
        Err(TelemetryError::Unreachable(_))
    ));
    assert_eq!(queued(&layout).len(), 1);
}

#[test]
fn nothing_is_sent_while_it_is_off_or_without_an_endpoint() {
    let (_home, layout) = folder();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    queue_after_configuring(&layout, false, Some(&endpoint));
    let telemetry = Telemetry::new(layout.clone(), Some(&endpoint));
    assert_eq!(telemetry.send().unwrap(), Sent::Everything);
    assert!(!layout.telemetry_key.exists());
    configure(&layout, true, None);
    let unaddressed = Telemetry::new(layout.clone(), None);
    assert_eq!(unaddressed.send().unwrap(), Sent::Everything);
    assert!(layout.telemetry_key.exists());
    assert!(listener.accept().is_err());
    assert_eq!(queued(&layout).len(), 1);
    assert!(matches!(
        unaddressed.delete(),
        Err(TelemetryError::NoEndpoint)
    ));
}

fn queue_after_configuring(layout: &Layout, enabled: bool, endpoint: Option<&str>) {
    configure(layout, enabled, endpoint);
    queue(layout, 1);
}

#[test]
fn deleting_asks_the_server_then_drops_the_queue_and_the_key() {
    let (_home, layout) = folder();
    let (endpoint, server) = serve_once("200 OK");
    queue_after_configuring(&layout, false, Some(&endpoint));
    Telemetry::new(layout.clone(), None).delete().unwrap();
    let request = server.join().unwrap();
    assert_eq!(request.line, "DELETE /v1/events HTTP/1.1");
    assert!(request.body.is_empty() && signed(&request, "DELETE"));
    assert!(queued(&layout).is_empty());
    assert!(!layout.telemetry_key.exists());
}

#[test]
fn a_refused_deletion_keeps_the_queue_and_the_key() {
    let (_home, layout) = folder();
    let (endpoint, server) = serve_once("401 Unauthorized");
    queue_after_configuring(&layout, true, Some(&endpoint));
    let outcome = Telemetry::new(layout.clone(), None).delete();
    assert!(matches!(outcome, Err(TelemetryError::Refused(401))));
    server.join().unwrap();
    assert_eq!(queued(&layout).len(), 1);
    assert!(layout.telemetry_key.exists());
}

fn identified_capture(enabled: bool) -> Rig {
    let mut rig = Rig::new(browser());
    let settings = Settings {
        telemetry_enabled: enabled,
        telemetry_endpoint: Some("http://127.0.0.1:1".into()),
        ..Settings::default()
    };
    let toml = settings.to_toml().unwrap();
    assert_eq!(rig.ask(Message::UpdateSettings { toml }), Message::Accepted);
    rig.at(0);
    rig.hear(watching(true));
    rig.at(1100);
    rig.play([1200, 1300, 1400]);
    rig.press(Action::Screenshot);
    rig.finish();
    rig
}

#[test]
fn an_identified_capture_and_its_edit_are_queued_only_when_enabled() {
    let mut rig = identified_capture(true);
    rig.ask(Message::AddCapture {
        kind: "pan".into(),
        path: "wide.png".into(),
        source: Some(1),
    });
    rig.ask(Message::AddCapture {
        kind: "gif".into(),
        path: "unrelated.gif".into(),
        source: None,
    });
    let events = queued(&rig.layout);
    let kinds: Vec<&str> = events.iter().map(|e| e.capture_type.as_str()).collect();
    assert_eq!(kinds, ["screenshot", "pan"]);
    assert_eq!(events[1].work_title, "作品: 第2期");
    assert_eq!(events[1].position_bucket, events[0].position_bucket);

    let rig = identified_capture(false);
    assert!(queued(&rig.layout).is_empty());
}
