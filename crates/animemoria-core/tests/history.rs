use std::path::{Path, PathBuf};

use animemoria_core::{CacheLimit, CaptureKind, History, HistoryError};

fn shot(history: &History, at: i64) -> i64 {
    history
        .record(CaptureKind::Screenshot, Path::new("a.png"), at)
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
        .record(CaptureKind::Replay, Path::new("b.mp4"), 30)
        .unwrap();
    history
        .record(CaptureKind::Recording, Path::new("c.mp4"), 10)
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
