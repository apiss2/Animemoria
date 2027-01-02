use std::collections::HashMap;
use std::time::Duration;

use animemoria_capture::WindowInfo;
use animemoria_core::{Playback, Viewing, WindowState, Work};
use animemoria_ipc::{PlaybackReport, VideoBox};

use super::Resident;

pub(crate) struct Heard {
    report: PlaybackReport,
    at: Duration,
    stopped_since: Duration,
}

impl Heard {
    const STALE: Duration = Duration::from_secs(5);

    fn playback(&self, now: Duration) -> Playback {
        if !self.report.playing {
            Playback::StoppedAt(self.stopped_since)
        } else if now.saturating_sub(self.at) > Self::STALE {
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

struct Failure {
    count: usize,
    until: Duration,
}

#[derive(Default)]
pub(crate) struct Windows {
    open: Vec<WindowInfo>,
    heard: HashMap<u64, Heard>,
    held_by_hand: Option<u64>,
    failures: HashMap<u64, Failure>,
}

impl Windows {
    pub(super) fn refresh(&mut self, open: Vec<WindowInfo>) {
        let shown = |id: u64| open.iter().any(|w| w.id == id);
        self.heard.retain(|id, _| shown(*id));
        self.failures.retain(|id, _| shown(*id));
        self.held_by_hand = self.held_by_hand.filter(|id| shown(*id));
        self.open = open;
    }

    pub(super) fn find(&self, window: u64) -> Option<&WindowInfo> {
        self.open.iter().find(|w| w.id == window)
    }

    pub(super) fn held_by_hand(&self) -> Option<u64> {
        self.held_by_hand
    }

    pub(super) fn hold_by_hand(&mut self, window: u64) {
        self.held_by_hand = Some(window);
    }

    pub(super) fn drop_hold(&mut self) {
        self.held_by_hand = None;
    }

    pub(super) fn failed(&mut self, window: u64, now: Duration) {
        const PAUSES: [u64; 3] = [5, 30, 300];
        let failure = self.failures.entry(window).or_insert(Failure {
            count: 0,
            until: now,
        });
        let pause = PAUSES[failure.count.min(PAUSES.len() - 1)];
        failure.until = now + Duration::from_secs(pause);
        failure.count += 1;
    }

    pub(super) fn resting(&self, window: u64, now: Duration) -> bool {
        self.failures
            .get(&window)
            .is_some_and(|failure| now < failure.until)
    }

    pub(super) fn retry_all(&mut self) {
        self.failures.clear();
    }

    fn heard(&self, window: u64) -> Option<&Heard> {
        let title = &self.find(window)?.title;
        self.heard
            .get(&window)
            .filter(|heard| title.contains(&heard.report.window_title))
    }
}

impl Resident {
    pub(super) fn played(&mut self, report: PlaybackReport) {
        let now = self.platform.desktop.now().unwrap_or_default();
        let tab = report.window_title.as_str();
        let found = self
            .windows
            .open
            .iter()
            .filter(|w| w.browser && !tab.is_empty() && w.title.contains(tab))
            .max_by_key(|w| (w.title.starts_with(tab), w.active))
            .map(|w| w.id);
        let Some(window) = found else {
            return;
        };
        let stopped_since = self
            .windows
            .heard
            .get(&window)
            .filter(|heard| !heard.report.playing)
            .map_or(now, |heard| heard.stopped_since);
        self.windows.heard.insert(
            window,
            Heard {
                report,
                at: now,
                stopped_since,
            },
        );
    }

    pub(super) fn states(&self, now: Duration) -> Vec<WindowState> {
        self.windows
            .open
            .iter()
            .map(|w| {
                let playback = self.windows.heard(w.id).map(|heard| heard.playback(now));
                w.state(playback.unwrap_or(Playback::Unknown))
            })
            .collect()
    }

    pub(super) fn video_box(&self, window: u64) -> Option<VideoBox> {
        self.windows.heard(window)?.report.video
    }

    pub(super) fn viewing(&self, window: u64) -> Viewing {
        let now = self.platform.desktop.now().unwrap_or_default();
        let heard = self.windows.heard(window);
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
        };
        if viewing.work.is_none() {
            self.fill_from_system(window, &mut viewing);
        }
        viewing
    }

    fn fill_from_system(&self, window: u64, viewing: &mut Viewing) {
        let Some(title) = self.windows.find(window).map(|w| w.title.as_str()) else {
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
            viewing.work = Work::from_window(title);
        }
    }
}
