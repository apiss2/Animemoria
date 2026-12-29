use std::time::Duration;

use animemoria_core::{Bookmark, Episode, NewBookmark, Playback, Viewing, WindowState, Work};
use animemoria_ipc::{BookmarkSummary, Message, PlaybackReport, VideoBox};

use super::Resident;

const STALE: Duration = Duration::from_secs(5);

pub(crate) struct Heard {
    report: PlaybackReport,
    at: Duration,
    stopped_since: Duration,
}

impl Heard {
    fn playback(&self, now: Duration) -> Playback {
        if !self.report.playing {
            Playback::StoppedAt(self.stopped_since)
        } else if now.saturating_sub(self.at) > STALE {
            Playback::StoppedAt(self.at)
        } else {
            Playback::Playing
        }
    }

    fn position(&self, now: Duration) -> Option<f64> {
        let reported = self
            .report
            .position_seconds
            .filter(|position| position.is_finite() && *position >= 0.0)?;
        let advanced = match self.playback(now) {
            Playback::Playing => now.saturating_sub(self.at),
            _ => Duration::ZERO,
        };
        Some(reported + advanced.as_secs_f64())
    }
}

impl Resident {
    pub(super) fn played(&mut self, report: PlaybackReport) {
        let now = self.platform.desktop.now().unwrap_or_default();
        let tab = report.window_title.as_str();
        let found = self
            .windows
            .iter()
            .filter(|w| !tab.is_empty() && w.title.contains(tab))
            .max_by_key(|w| (w.title.starts_with(tab), w.active))
            .map(|w| w.id);
        let Some(window) = found else {
            return;
        };
        let stopped_since = self
            .heard
            .get(&window)
            .filter(|heard| !heard.report.playing)
            .map_or(now, |heard| heard.stopped_since);
        self.heard.insert(
            window,
            Heard {
                report,
                at: now,
                stopped_since,
            },
        );
    }

    fn heard(&self, window: u64) -> Option<&Heard> {
        let title = &self.windows.iter().find(|w| w.id == window)?.title;
        self.heard
            .get(&window)
            .filter(|heard| title.contains(&heard.report.window_title))
    }

    pub(super) fn states(&self, now: Duration) -> Vec<WindowState> {
        self.windows
            .iter()
            .map(|w| {
                let playback = self.heard(w.id).map(|heard| heard.playback(now));
                w.state(playback.unwrap_or(Playback::Unknown))
            })
            .collect()
    }

    pub(super) fn video_box(&self, window: u64) -> Option<VideoBox> {
        self.heard(window)?.report.video
    }

    pub(super) fn viewing(&self, window: u64) -> Viewing {
        let now = self.platform.desktop.now().unwrap_or_default();
        let heard = self.heard(window);
        let mut viewing = Viewing {
            work: heard.and_then(|heard| {
                Work::from_extension(
                    heard.report.work_title.as_deref(),
                    heard.report.episode.as_deref(),
                    heard.report.confidence,
                )
            }),
            position_seconds: heard.and_then(|heard| heard.position(now)),
            service: heard.and_then(|heard| heard.report.service.clone()),
            url: heard.and_then(|heard| heard.report.url.clone()),
        };
        if viewing.work.is_none() {
            self.fill_from_system(window, &mut viewing);
        }
        viewing
    }

    fn fill_from_system(&self, window: u64, viewing: &mut Viewing) {
        let Some(title) = self.title(window) else {
            return;
        };
        let shown = self
            .platform
            .media
            .sessions()
            .into_iter()
            .find(|session| !session.title.is_empty() && title.contains(&session.title));
        if let Some(session) = shown {
            viewing.work = Work::from_media(&session.title, &session.artist);
            viewing.position_seconds = viewing
                .position_seconds
                .or(session.position.map(|position| position.as_secs_f64()));
        }
        if viewing.work.is_none() {
            viewing.work = Work::from_window(&title);
        }
    }

    pub(super) fn bookmark(&mut self) {
        match self.add_bookmark() {
            Ok(label) => {
                self.shell.osd.show("ブックマークしました");
                self.notify("ブックマークしました", &label);
            }
            Err(error) => self.report("ブックマークできません", &error),
        }
    }

    fn add_bookmark(&mut self) -> Result<String, String> {
        let now = self.platform.desktop.now().map_err(|e| e.to_string())?;
        self.refresh_windows().map_err(|e| e.to_string())?;
        let window = self.target(now).ok_or("対象のウィンドウがありません")?;
        let viewing = self.viewing(window);
        let (title, episode) = match viewing.work {
            Some(work) => (work.title, work.episode.as_ref().map(Episode::label)),
            None => (self.title(window).unwrap_or_default(), None),
        };
        let label = episode
            .as_ref()
            .map_or_else(|| title.clone(), |episode| format!("{title} {episode}"));
        let bookmark = NewBookmark {
            title,
            episode,
            position_seconds: viewing.position_seconds,
            url: viewing.url,
        };
        let created = (self.clock)().timestamp_millis();
        self.history
            .add_bookmark(&bookmark, created)
            .map_err(|e| e.to_string())?;
        Ok(label)
    }

    pub(super) fn bookmarks(&self) -> Result<Message, String> {
        let bookmarks = self.history.bookmarks().map_err(|e| e.to_string())?;
        Ok(Message::Bookmarks {
            bookmarks: bookmarks.into_iter().map(summary).collect(),
        })
    }

    pub(super) fn set_memo(&self, id: i64, memo: &str) -> Result<Message, String> {
        found(self.history.set_memo(id, memo).map_err(|e| e.to_string())?)
    }

    pub(super) fn delete_bookmark(&self, id: i64) -> Result<Message, String> {
        found(
            self.history
                .delete_bookmark(id)
                .map_err(|e| e.to_string())?,
        )
    }
}

fn found(changed: bool) -> Result<Message, String> {
    if changed {
        Ok(Message::Accepted)
    } else {
        Err("bookmark does not exist".to_owned())
    }
}

fn summary(bookmark: Bookmark) -> BookmarkSummary {
    BookmarkSummary {
        id: bookmark.id,
        title: bookmark.content.title,
        episode: bookmark.content.episode,
        position_seconds: bookmark.content.position_seconds,
        url: bookmark.content.url,
        memo: bookmark.memo,
        created_unix_ms: bookmark.created_unix_ms,
    }
}
