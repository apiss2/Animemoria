use std::path::{Path, PathBuf};

use animemoria_core::{
    CacheLimit, CaptureKind, Episode, History, HistoryError, NewBookmark, Viewing, Work,
};

fn shot(history: &History, at: i64) -> i64 {
    history
        .record(
            CaptureKind::Screenshot,
            Path::new("a.png"),
            at,
            &Viewing::default(),
        )
        .unwrap()
}

fn cached(history: &History, name: &str, bytes: u64) -> i64 {
    let id = shot(history, 0);
    history
        .cache_candidates(id, Path::new(name), bytes)
        .unwrap();
    id
}

fn limit(entries: usize, bytes: u64) -> CacheLimit {
    CacheLimit { entries, bytes }
}

fn names(paths: &[PathBuf]) -> Vec<&str> {
    paths.iter().map(|p| p.to_str().unwrap()).collect()
}

#[test]
fn keeps_captures_across_reopening_newest_first() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("history.db");
    let history = History::open(&path).unwrap();
    shot(&history, 20);
    let replay = history
        .record(
            CaptureKind::Replay,
            Path::new("b.mp4"),
            30,
            &Viewing::default(),
        )
        .unwrap();
    history
        .record(
            CaptureKind::Recording,
            Path::new("c.mp4"),
            10,
            &Viewing::default(),
        )
        .unwrap();
    history
        .cache_candidates(replay, Path::new("cache"), 1)
        .unwrap();
    drop(history);
    let history = History::open(&path).unwrap();
    let recent = history.recent(2).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].kind, CaptureKind::Replay);
    assert_eq!(recent[0].candidates.as_deref(), Some(Path::new("cache")));
    assert_eq!(recent[1].saved_path, Path::new("a.png"));
    assert_eq!(recent[1].candidates, None);
    assert_eq!(history.recent(10).unwrap()[2].kind, CaptureKind::Recording);
    assert!(path.with_extension("db-wal").exists());
}

#[test]
fn refuses_a_database_from_another_version() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("history.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 9)
        .unwrap();
    assert!(matches!(
        History::open(&path),
        Err(HistoryError::Version(9))
    ));
}

#[test]
fn refuses_a_cache_for_an_unknown_capture() {
    let history = History::open(Path::new(":memory:")).unwrap();
    assert!(history.cache_candidates(7, Path::new("x"), 1).is_err());
    assert_eq!(history.use_candidates(7).unwrap(), None);
}

#[test]
fn evicts_the_least_recently_used_beyond_the_count() {
    let history = History::open(Path::new(":memory:")).unwrap();
    let first = cached(&history, "first", 1);
    cached(&history, "second", 1);
    cached(&history, "third", 1);
    let used = history.use_candidates(first).unwrap();
    assert_eq!(used.as_deref(), Some(Path::new("first")));
    let evicted = history.evict_candidates(limit(2, 100)).unwrap();
    assert_eq!(names(&evicted), ["second"]);
    assert!(history.evict_candidates(limit(2, 100)).unwrap().is_empty());
    assert_eq!(history.recent(10).unwrap().len(), 3);
}

#[test]
fn evicts_beyond_the_byte_size() {
    let history = History::open(Path::new(":memory:")).unwrap();
    cached(&history, "old", 60);
    cached(&history, "new", 40);
    assert!(history.evict_candidates(limit(9, 100)).unwrap().is_empty());
    let evicted = history.evict_candidates(limit(9, 99)).unwrap();
    assert_eq!(names(&evicted), ["old"]);
    let default = CacheLimit::default();
    assert_eq!((default.entries, default.bytes), (20, 2 << 30));
}

const VERSION_ONE: &str = "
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
INSERT INTO captures (kind, saved_path, created_unix_ms) VALUES ('screenshot', 'old.png', 5);
INSERT INTO candidate_cache VALUES (1, 'kept', 3, 1);
PRAGMA user_version = 1;
";

#[test]
fn upgrades_the_first_version_without_losing_entries() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("history.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(VERSION_ONE)
        .unwrap();
    let history = History::open(&path).unwrap();
    let old = history.get(1).unwrap().unwrap();
    assert_eq!(old.saved_path, Path::new("old.png"));
    assert_eq!(old.candidates.as_deref(), Some(Path::new("kept")));
    assert_eq!(old.viewing, Viewing::default());
    assert!(history.bookmarks().unwrap().is_empty());
    drop(history);
    assert_eq!(History::open(&path).unwrap().recent(9).unwrap().len(), 1);
}

#[test]
fn keeps_what_was_being_watched_with_a_capture() {
    let history = History::open(Path::new(":memory:")).unwrap();
    let viewing = Viewing {
        work: Some(Work {
            title: "作品".into(),
            episode: Some(Episode::Number(3)),
            confidence: 0.95,
        }),
        position_seconds: Some(61.5),
        service: Some("danime".into()),
        url: None,
    };
    let id = history
        .record(CaptureKind::Screenshot, Path::new("a.png"), 1, &viewing)
        .unwrap();
    assert_eq!(history.get(id).unwrap().unwrap().viewing, viewing);
}

fn bookmark(title: &str) -> NewBookmark {
    NewBookmark {
        title: title.into(),
        episode: Some("第1話".into()),
        position_seconds: Some(12.0),
        url: Some("https://example.invalid/watch".into()),
    }
}

#[test]
fn bookmarks_are_listed_newest_first_edited_and_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("history.db");
    let history = History::open(&path).unwrap();
    let first = history.add_bookmark(&bookmark("一"), 10).unwrap();
    let second = history.add_bookmark(&bookmark("二"), 20).unwrap();
    assert!(history.set_memo(first, "名場面").unwrap());
    drop(history);

    let history = History::open(&path).unwrap();
    let listed = history.bookmarks().unwrap();
    assert_eq!(listed[0].id, second);
    assert_eq!(listed[1].content, bookmark("一"));
    assert_eq!(
        (listed[1].memo.as_str(), listed[1].created_unix_ms),
        ("名場面", 10)
    );
    assert!(history.delete_bookmark(first).unwrap());
    assert!(!history.delete_bookmark(first).unwrap());
    assert!(!history.set_memo(first, "x").unwrap());
    assert_eq!(history.bookmarks().unwrap().len(), 1);
}
