use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, params};
use thiserror::Error;

use crate::{Episode, Work};

const SCHEMA: &str = "
CREATE TABLE captures (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    saved_path TEXT NOT NULL,
    created_unix_ms INTEGER NOT NULL
);
CREATE TABLE candidate_cache (
    capture_id INTEGER PRIMARY KEY REFERENCES captures(id) ON DELETE CASCADE,
    directory TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    used INTEGER NOT NULL
);
PRAGMA user_version = 1;
";
const WORKS: &str = "
ALTER TABLE captures ADD COLUMN work_title TEXT;
ALTER TABLE captures ADD COLUMN episode TEXT;
ALTER TABLE captures ADD COLUMN position_seconds REAL;
ALTER TABLE captures ADD COLUMN service TEXT;
ALTER TABLE captures ADD COLUMN confidence REAL;
CREATE TABLE bookmarks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    work_title TEXT NOT NULL,
    episode TEXT,
    position_seconds REAL,
    url TEXT,
    memo TEXT NOT NULL DEFAULT '',
    created_unix_ms INTEGER NOT NULL
);
PRAGMA user_version = 2;
";
const MIGRATIONS: [&str; 2] = [SCHEMA, WORKS];
const COLUMNS: &str = "SELECT id, kind, saved_path, created_unix_ms, directory,
    work_title, episode, position_seconds, service, confidence FROM captures
    LEFT JOIN candidate_cache ON capture_id = id";

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error("database version {0} is not supported")]
    Version(i64),
    #[error("path is not valid UTF-8")]
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureKind {
    Screenshot,
    Replay,
    Recording,
    Gif,
}

impl CaptureKind {
    const ALL: [Self; 4] = [Self::Screenshot, Self::Replay, Self::Recording, Self::Gif];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Screenshot => "screenshot",
            Self::Replay => "replay",
            Self::Recording => "recording",
            Self::Gif => "gif",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Viewing {
    pub work: Option<Work>,
    pub position_seconds: Option<f64>,
    pub service: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    pub id: i64,
    pub kind: CaptureKind,
    pub saved_path: PathBuf,
    pub created_unix_ms: i64,
    pub candidates: Option<PathBuf>,
    pub viewing: Viewing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheLimit {
    pub entries: usize,
    pub bytes: u64,
}

impl Default for CacheLimit {
    fn default() -> Self {
        Self {
            entries: 20,
            bytes: 2 << 30,
        }
    }
}

pub struct History {
    pub(crate) database: Connection,
}

impl History {
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        let database = Connection::open(path)?;
        database.pragma_update(None, "journal_mode", "WAL")?;
        database.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = database.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let pending = usize::try_from(version)
            .ok()
            .and_then(|applied| MIGRATIONS.get(applied..))
            .ok_or(HistoryError::Version(version))?;
        if !pending.is_empty() {
            database.execute_batch(&format!("BEGIN;{}COMMIT;", pending.concat()))?;
        }
        Ok(Self { database })
    }

    pub fn record(
        &self,
        kind: CaptureKind,
        saved_path: &Path,
        created_unix_ms: i64,
        viewing: &Viewing,
    ) -> Result<i64, HistoryError> {
        let work = viewing.work.as_ref();
        self.database.execute(
            "INSERT INTO captures (kind, saved_path, created_unix_ms,
             work_title, episode, position_seconds, service, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                kind.name(),
                text(saved_path)?,
                created_unix_ms,
                work.map(|work| &work.title),
                work.and_then(|work| work.episode.as_ref().map(Episode::label)),
                viewing.position_seconds,
                viewing.service,
                work.map(|work| work.confidence),
            ],
        )?;
        Ok(self.database.last_insert_rowid())
    }

    pub fn get(&self, id: i64) -> Result<Option<Capture>, HistoryError> {
        let found = self
            .database
            .query_row(&format!("{COLUMNS} WHERE id = ?1"), [id], capture)
            .optional()?;
        Ok(found)
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<Capture>, HistoryError> {
        let mut query = self.database.prepare(&format!(
            "{COLUMNS} ORDER BY created_unix_ms DESC, id DESC LIMIT ?1"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = query.query_map([limit], capture)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn cache_candidates(
        &self,
        capture: i64,
        directory: &Path,
        bytes: u64,
    ) -> Result<(), HistoryError> {
        self.database.execute(
            "INSERT INTO candidate_cache (capture_id, directory, bytes, used)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(used), 0) + 1 FROM candidate_cache))",
            params![
                capture,
                text(directory)?,
                i64::try_from(bytes).unwrap_or(i64::MAX)
            ],
        )?;
        Ok(())
    }

    pub fn use_candidates(&self, capture: i64) -> Result<Option<PathBuf>, HistoryError> {
        let found = self
            .database
            .query_row(
                "UPDATE candidate_cache
                 SET used = (SELECT MAX(used) + 1 FROM candidate_cache)
                 WHERE capture_id = ?1 RETURNING directory",
                [capture],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(found.map(PathBuf::from))
    }

    pub fn evict_candidates(&self, limit: CacheLimit) -> Result<Vec<PathBuf>, HistoryError> {
        let mut query = self.database.prepare(
            "SELECT capture_id, directory, bytes FROM candidate_cache ORDER BY used DESC",
        )?;
        let entries = query
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut total = 0_u64;
        let mut evicted = Vec::new();
        for (index, (id, directory, bytes)) in entries.into_iter().enumerate() {
            total = total.saturating_add(bytes.unsigned_abs());
            if index >= limit.entries || total > limit.bytes {
                self.database
                    .execute("DELETE FROM candidate_cache WHERE capture_id = ?1", [id])?;
                evicted.push(PathBuf::from(directory));
            }
        }
        Ok(evicted)
    }
}

fn text(path: &Path) -> Result<&str, HistoryError> {
    path.to_str().ok_or(HistoryError::Path)
}

fn capture(row: &Row) -> rusqlite::Result<Capture> {
    let name: String = row.get(1)?;
    let kind = CaptureKind::ALL
        .into_iter()
        .find(|kind| kind.name() == name)
        .ok_or_else(|| {
            rusqlite::Error::InvalidColumnType(1, name.clone(), rusqlite::types::Type::Text)
        })?;
    Ok(Capture {
        id: row.get(0)?,
        kind,
        saved_path: row.get::<_, String>(2)?.into(),
        created_unix_ms: row.get(3)?,
        candidates: row.get::<_, Option<String>>(4)?.map(PathBuf::from),
        viewing: viewing(row)?,
    })
}

fn viewing(row: &Row) -> rusqlite::Result<Viewing> {
    let title: Option<String> = row.get(5)?;
    let episode: Option<String> = row.get(6)?;
    let confidence: Option<f64> = row.get(9)?;
    Ok(Viewing {
        work: title.map(|title| Work {
            title,
            episode: episode.as_deref().and_then(Episode::parse),
            confidence: confidence.unwrap_or_default(),
        }),
        position_seconds: row.get(7)?,
        service: row.get(8)?,
        url: None,
    })
}
