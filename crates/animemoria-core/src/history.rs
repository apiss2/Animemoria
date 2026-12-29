use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, params};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 1;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub id: i64,
    pub kind: CaptureKind,
    pub saved_path: PathBuf,
    pub created_unix_ms: i64,
    pub candidates: Option<PathBuf>,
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
    database: Connection,
}

impl History {
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        let database = Connection::open(path)?;
        database.pragma_update(None, "journal_mode", "WAL")?;
        database.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = database.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => database.execute_batch(&format!("BEGIN;{SCHEMA}COMMIT;"))?,
            SCHEMA_VERSION => {}
            other => return Err(HistoryError::Version(other)),
        }
        Ok(Self { database })
    }

    pub fn record(
        &self,
        kind: CaptureKind,
        saved_path: &Path,
        created_unix_ms: i64,
    ) -> Result<i64, HistoryError> {
        self.database.execute(
            "INSERT INTO captures (kind, saved_path, created_unix_ms) VALUES (?1, ?2, ?3)",
            params![kind.name(), text(saved_path)?, created_unix_ms],
        )?;
        Ok(self.database.last_insert_rowid())
    }

    pub fn get(&self, id: i64) -> Result<Option<Capture>, HistoryError> {
        let found = self
            .database
            .query_row(
                "SELECT id, kind, saved_path, created_unix_ms, directory FROM captures
                 LEFT JOIN candidate_cache ON capture_id = id WHERE id = ?1",
                [id],
                capture,
            )
            .optional()?;
        Ok(found)
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<Capture>, HistoryError> {
        let mut query = self.database.prepare(
            "SELECT id, kind, saved_path, created_unix_ms, directory FROM captures
             LEFT JOIN candidate_cache ON capture_id = id
             ORDER BY created_unix_ms DESC, id DESC LIMIT ?1",
        )?;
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
    })
}
