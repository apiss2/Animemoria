use rusqlite::params;

use crate::{History, HistoryError};

#[derive(Debug, Clone, PartialEq)]
pub struct NewBookmark {
    pub title: String,
    pub episode: Option<String>,
    pub position_seconds: Option<f64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bookmark {
    pub id: i64,
    pub content: NewBookmark,
    pub memo: String,
    pub created_unix_ms: i64,
}

impl History {
    pub fn add_bookmark(
        &self,
        bookmark: &NewBookmark,
        created_unix_ms: i64,
    ) -> Result<i64, HistoryError> {
        self.database.execute(
            "INSERT INTO bookmarks
             (work_title, episode, position_seconds, url, created_unix_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                bookmark.title,
                bookmark.episode,
                bookmark.position_seconds,
                bookmark.url,
                created_unix_ms
            ],
        )?;
        Ok(self.database.last_insert_rowid())
    }

    pub fn bookmarks(&self) -> Result<Vec<Bookmark>, HistoryError> {
        let mut query = self.database.prepare(
            "SELECT id, work_title, episode, position_seconds, url, memo, created_unix_ms
             FROM bookmarks ORDER BY created_unix_ms DESC, id DESC",
        )?;
        let rows = query.query_map([], |row| {
            Ok(Bookmark {
                id: row.get(0)?,
                content: NewBookmark {
                    title: row.get(1)?,
                    episode: row.get(2)?,
                    position_seconds: row.get(3)?,
                    url: row.get(4)?,
                },
                memo: row.get(5)?,
                created_unix_ms: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_memo(&self, id: i64, memo: &str) -> Result<bool, HistoryError> {
        let changed = self.database.execute(
            "UPDATE bookmarks SET memo = ?2 WHERE id = ?1",
            params![id, memo],
        )?;
        Ok(changed > 0)
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<bool, HistoryError> {
        let changed = self
            .database
            .execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }
}
