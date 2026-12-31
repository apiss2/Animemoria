use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use animemoria_core::{
    History, HistoryError, Identity, Settings, SettingsError, TelemetryEvent, telemetry_endpoint,
};
use thiserror::Error;

use crate::Layout;

#[derive(Debug, Error)]
pub enum TelemetryError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    History(#[from] HistoryError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Tls(#[from] native_tls::Error),
    #[error(transparent)]
    Payload(#[from] serde_json::Error),
    #[error("the server cannot be reached: {0}")]
    Unreachable(String),
    #[error("the server answered {0}")]
    Refused(u16),
    #[error("送り先が設定されていません")]
    NoEndpoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Everything,
    Part,
}

pub struct Telemetry {
    layout: Layout,
    built_in: Option<String>,
}

impl Telemetry {
    pub fn new(layout: Layout, built_in: Option<&str>) -> Self {
        Self {
            layout,
            built_in: built_in.map(str::to_owned),
        }
    }

    pub fn built(layout: Layout) -> Self {
        const BUILT_IN: Option<&str> = option_env!("ANIMEMORIA_TELEMETRY_ENDPOINT");
        Self::new(layout, BUILT_IN)
    }

    pub fn send(&self) -> Result<Sent, TelemetryError> {
        const BATCH: usize = 50;
        let settings = Settings::load(&self.layout.settings)?;
        if !settings.telemetry_enabled {
            return Ok(Sent::Everything);
        }
        let identity = Identity::load_or_create(&self.layout.telemetry_key)?;
        let Some(endpoint) = self.endpoint(&settings) else {
            return Ok(Sent::Everything);
        };
        let history = History::open(&self.layout.history)?;
        let queued = history.queued_telemetry(BATCH, unix_time().as_millis() as i64)?;
        if queued.is_empty() {
            return Ok(Sent::Everything);
        }
        let (ids, events): (Vec<i64>, Vec<TelemetryEvent>) = queued.into_iter().unzip();
        let body = serde_json::to_vec(&serde_json::json!({ "events": events }))?;
        request(&endpoint, &identity, "POST", &body)?;
        history.forget_telemetry(&ids)?;
        Ok(if ids.len() == BATCH {
            Sent::Part
        } else {
            Sent::Everything
        })
    }

    pub fn delete(&self) -> Result<(), TelemetryError> {
        let settings = Settings::load(&self.layout.settings)?;
        let endpoint = self.endpoint(&settings).ok_or(TelemetryError::NoEndpoint)?;
        self.layout.create()?;
        let identity = Identity::load_or_create(&self.layout.telemetry_key)?;
        request(&endpoint, &identity, "DELETE", &[])?;
        History::open(&self.layout.history)?.clear_telemetry()?;
        std::fs::remove_file(&self.layout.telemetry_key)?;
        Ok(())
    }

    pub(crate) fn run_in_background(self) -> Sender<()> {
        let (stop, stopped) = channel();
        thread::spawn(move || {
            let mut failures = 0;
            loop {
                let outcome = self.send();
                failures = match &outcome {
                    Ok(_) => 0,
                    Err(error) => {
                        tracing::warn!(%error, "statistics are not sent");
                        failures + 1
                    }
                };
                let wait = pause(failures, outcome.ok());
                if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
        stop
    }

    fn endpoint(&self, settings: &Settings) -> Option<String> {
        telemetry_endpoint(
            settings.telemetry_endpoint.as_deref(),
            self.built_in.as_deref(),
        )
    }
}

pub(crate) fn pause(failures: u32, sent: Option<Sent>) -> Duration {
    const IDLE: Duration = Duration::from_secs(60);
    const FIRST_RETRY: Duration = Duration::from_secs(30);
    const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);
    match (failures, sent) {
        (0, Some(Sent::Part)) => Duration::ZERO,
        (0, _) => IDLE,
        _ => FIRST_RETRY
            .saturating_mul(1 << (failures - 1).min(16))
            .min(LONGEST_RETRY),
    }
}

fn unix_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn request(
    endpoint: &str,
    identity: &Identity,
    method: &str,
    body: &[u8],
) -> Result<(), TelemetryError> {
    const PATH: &str = "/v1/events";
    const PATIENCE: Duration = Duration::from_secs(10);
    let agent = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(native_tls::TlsConnector::new()?))
        .timeout(PATIENCE)
        .redirects(0)
        .build();
    let timestamp = unix_time().as_secs();
    let answer = agent
        .request(method, &format!("{endpoint}{PATH}"))
        .set("Content-Type", "application/json")
        .set("X-Animemoria-PubKey", &identity.public_key())
        .set("X-Animemoria-Timestamp", &timestamp.to_string())
        .set(
            "X-Animemoria-Signature",
            &identity.sign(method, PATH, timestamp, body),
        )
        .send_bytes(body);
    match answer {
        Ok(response) if (200..300).contains(&response.status()) => Ok(()),
        Ok(response) => Err(TelemetryError::Refused(response.status())),
        Err(ureq::Error::Status(status, _)) => Err(TelemetryError::Refused(status)),
        Err(error) => Err(TelemetryError::Unreachable(error.to_string())),
    }
}
