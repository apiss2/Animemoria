use animemoria_core::{
    CaptureKind, Episode, History, Identity, TelemetryEvent, Viewing, Work, telemetry_endpoint,
};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

const AT: i64 = 1_798_740_000_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

fn viewing() -> Viewing {
    Viewing {
        work: Some(Work {
            title: "作品".into(),
            episode: Some(Episode::Number(11)),
            confidence: 0.95,
        }),
        position_seconds: Some(754.9),
        service: Some("danime".into()),
    }
}

fn event_of(viewing: &Viewing) -> Option<TelemetryEvent> {
    TelemetryEvent::from_capture(CaptureKind::Screenshot, viewing, AT + 2_700_000)
}

fn changed(change: impl FnOnce(&mut Viewing)) -> Option<TelemetryEvent> {
    let mut viewing = viewing();
    change(&mut viewing);
    event_of(&viewing)
}

fn work(viewing: &mut Viewing) -> &mut Work {
    viewing.work.as_mut().unwrap()
}

#[test]
fn an_event_carries_only_the_listed_fields_in_rounded_form() {
    let sent = serde_json::to_value(event_of(&viewing()).unwrap()).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({
            "work_title": "作品",
            "episode": "第11話",
            "position_bucket": 750,
            "service_id": "danime",
            "capture_type": "screenshot",
            "confidence": 0.95,
            "app_version": env!("CARGO_PKG_VERSION"),
            "timestamp_hour": "2026-12-31T18:00:00Z",
        })
    );
}

#[test]
fn a_capture_that_is_not_identified_well_enough_makes_no_event() {
    assert!(changed(|v| v.work = None).is_none());
    assert!(changed(|v| v.service = None).is_none());
    assert!(changed(|v| v.service = Some("other".into())).is_none());
    assert!(changed(|v| v.position_seconds = None).is_none());
    assert!(changed(|v| v.position_seconds = Some(-0.1)).is_none());
    assert!(changed(|v| v.position_seconds = Some(7200.1)).is_none());
    assert!(changed(|v| v.position_seconds = Some(f64::NAN)).is_none());
    assert!(changed(|v| work(v).confidence = 0.79).is_none());
    assert!(changed(|v| work(v).confidence = 1.01).is_none());
    assert!(changed(|v| work(v).title = String::new()).is_none());
    assert!(changed(|v| work(v).title = "あ".repeat(121)).is_none());
    assert!(changed(|v| work(v).episode = Some(Episode::Special("x".repeat(41)))).is_none());
}

#[test]
fn the_limits_themselves_are_accepted() {
    let edge = changed(|v| {
        v.position_seconds = Some(7200.0);
        work(v).confidence = 0.8;
        work(v).title = "あ".repeat(120);
        work(v).episode = None;
    })
    .unwrap();
    assert_eq!((edge.position_bucket, edge.episode.as_str()), (7200, ""));
    let start = changed(|v| v.position_seconds = Some(4.9)).unwrap();
    assert_eq!(start.position_bucket, 0);
}

#[test]
fn the_queue_keeps_events_for_seven_days() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("history.db");
    let event = event_of(&viewing()).unwrap();
    {
        let history = History::open(&path).unwrap();
        history.queue_telemetry(&event, AT).unwrap();
        history.queue_telemetry(&event, AT + DAY).unwrap();
        history.queue_telemetry(&event, AT + 2 * DAY).unwrap();
    }
    let history = History::open(&path).unwrap();
    assert_eq!(history.queued_telemetry(50, AT + 7 * DAY).unwrap().len(), 3);
    let kept = history.queued_telemetry(50, AT + 7 * DAY + 1).unwrap();
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].1, event);
    assert_eq!(history.queued_telemetry(1, AT + 2 * DAY).unwrap().len(), 1);
    history.forget_telemetry(&[kept[0].0]).unwrap();
    assert_eq!(history.queued_telemetry(50, AT + 2 * DAY).unwrap().len(), 1);
    history.clear_telemetry().unwrap();
    assert!(history.queued_telemetry(50, AT).unwrap().is_empty());
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn a_key_is_made_once_and_signs_the_request() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("telemetry.key");
    let identity = Identity::load_or_create(&path).unwrap();
    let again = Identity::load_or_create(&path).unwrap();
    assert_eq!(identity.public_key(), again.public_key());
    assert_eq!(std::fs::read(&path).unwrap().len(), 32);

    let signature = identity.sign("POST", "/v1/events", 1_798_740_000, b"{}");
    let message = format!(
        "POST\n/v1/events\n1798740000\n{:x}",
        HexOf(&Sha256::digest(b"{}"))
    );
    let public = bytes(&identity.public_key()).try_into().unwrap();
    VerifyingKey::from_bytes(&public)
        .unwrap()
        .verify(
            message.as_bytes(),
            &Signature::from_slice(&bytes(&signature)).unwrap(),
        )
        .unwrap();

    let other = Identity::load_or_create(&folder.path().join("other.key")).unwrap();
    assert_ne!(other.public_key(), identity.public_key());
    std::fs::write(&path, b"short").unwrap();
    assert!(Identity::load_or_create(&path).is_err());
    assert!(Identity::load_or_create(folder.path()).is_err());
}

struct HexOf<'a>(&'a [u8]);

impl std::fmt::LowerHex for HexOf<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

#[cfg(unix)]
#[test]
fn the_key_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("telemetry.key");
    Identity::load_or_create(&path).unwrap();
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn the_configured_endpoint_wins_over_the_built_in_one() {
    let configured = Some("http://127.0.0.1:8787/");
    let built = Some("https://built.example.com");
    assert_eq!(
        telemetry_endpoint(configured, built).as_deref(),
        Some("http://127.0.0.1:8787")
    );
    assert_eq!(telemetry_endpoint(None, built).as_deref(), built);
    assert_eq!(telemetry_endpoint(None, None), None);
    assert_eq!(telemetry_endpoint(None, Some("http://example.com")), None);
}
