use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use chrono::{DateTime, SecondsFormat};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{CaptureKind, Episode, Viewing};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelemetryEvent {
    pub work_title: String,
    pub episode: String,
    pub position_bucket: u32,
    pub service_id: String,
    pub capture_type: String,
    pub confidence: f64,
    pub app_version: String,
    pub timestamp_hour: String,
}

impl TelemetryEvent {
    pub fn from_capture(
        kind: CaptureKind,
        viewing: &Viewing,
        created_unix_ms: i64,
    ) -> Option<Self> {
        const SERVICES: [&str; 1] = ["danime"];
        const CONFIDENCE: std::ops::RangeInclusive<f64> = 0.8..=1.0;
        const TITLE_CHARACTERS: std::ops::RangeInclusive<usize> = 1..=120;
        const EPISODE_CHARACTERS: usize = 40;
        const LAST_POSITION: f64 = 7200.0;
        const BUCKET: u32 = 5;
        const HOUR: i64 = 3600;
        let work = viewing.work.as_ref()?;
        let service = viewing
            .service
            .as_deref()
            .filter(|service| SERVICES.contains(service))?;
        let position = viewing
            .position_seconds
            .filter(|position| (0.0..=LAST_POSITION).contains(position))?;
        let episode = work
            .episode
            .as_ref()
            .map(Episode::label)
            .unwrap_or_default();
        let fits = TITLE_CHARACTERS.contains(&work.title.chars().count())
            && episode.chars().count() <= EPISODE_CHARACTERS
            && CONFIDENCE.contains(&work.confidence);
        if !fits {
            return None;
        }
        let seconds = created_unix_ms.div_euclid(1000);
        let hour = DateTime::from_timestamp(seconds - seconds.rem_euclid(HOUR), 0)?;
        Some(Self {
            work_title: work.title.clone(),
            episode,
            position_bucket: position as u32 / BUCKET * BUCKET,
            service_id: service.to_owned(),
            capture_type: kind.name().to_owned(),
            confidence: work.confidence,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            timestamp_hour: hour.to_rfc3339_opts(SecondsFormat::Secs, true),
        })
    }
}

pub struct Identity(SigningKey);

impl Identity {
    pub fn load_or_create(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(secret) => Self::from_secret(&secret),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::create(path),
            Err(error) => Err(error),
        }
    }

    pub fn public_key(&self) -> String {
        hex(self.0.verifying_key().as_bytes())
    }

    pub fn sign(&self, method: &str, path: &str, timestamp: u64, body: &[u8]) -> String {
        let message = format!(
            "{method}\n{path}\n{timestamp}\n{}",
            hex(&Sha256::digest(body))
        );
        hex(&self.0.sign(message.as_bytes()).to_bytes())
    }

    fn from_secret(secret: &[u8]) -> io::Result<Self> {
        let secret = secret
            .try_into()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the key is damaged"))?;
        Ok(Self(SigningKey::from_bytes(secret)))
    }

    fn create(path: &Path) -> io::Result<Self> {
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(path) {
            Ok(mut file) => {
                file.write_all(&secret)?;
                file.sync_all()?;
                Self::from_secret(&secret)
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Self::from_secret(&std::fs::read(path)?)
            }
            Err(error) => Err(error),
        }
    }
}

pub fn telemetry_endpoint(configured: Option<&str>, built_in: Option<&str>) -> Option<String> {
    configured
        .or(built_in)
        .filter(|url| is_telemetry_endpoint(url))
        .map(|url| url.trim_end_matches('/').to_owned())
}

pub(crate) fn is_telemetry_endpoint(url: &str) -> bool {
    let (rest, local_only) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (rest, false),
        (None, Some(rest)) => (rest, true),
        (None, None) => return false,
    };
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    let named = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let numbered = port.is_none_or(|port| {
        port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0)
    });
    let allowed = !local_only || matches!(host, "127.0.0.1" | "localhost");
    named && numbered && allowed
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
