use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use animemoria_capture::{CaptureError, CaptureEvent, EventSink};
use animemoria_core::{CacheLimit, CaptureKind, PixelRect};
use animemoria_ipc::Screen;
use animemoria_media::{RawFrame, rgb, write_candidates, write_png};

use super::watch::stop;
use super::{Event, Outcome, Resident};
use crate::Clipboard;
use crate::region::region;

struct Shot {
    frame: RawFrame,
    region: PixelRect,
}

#[derive(Default)]
pub(crate) struct Screenshots {
    pending: Vec<Pending>,
    unfinished: BTreeMap<i64, bool>,
    taken: u64,
}

struct Pending {
    ticket: u64,
    shot: Shot,
    frames: Option<Vec<RawFrame>>,
    capture: Option<i64>,
}

impl Resident {
    pub(super) fn screenshot(&mut self, pressed: Instant) {
        match self.shoot(pressed) {
            Ok(()) => {}
            Err(error) => self.report("撮影できません", &error.to_string()),
        }
    }

    fn shoot(&mut self, pressed: Instant) -> Result<(), CaptureError> {
        let now = self.platform.desktop.now()?;
        let shown = now.saturating_sub(pressed.elapsed());
        self.platform.desktop.retry_access();
        self.refresh_windows()?;
        self.windows.retry_all();
        let window = self.shown_target(now).ok_or(CaptureError::WindowNotFound)?;
        let delay = Duration::from_secs_f64(self.settings.delay_seconds);
        let captured = self
            .live
            .active
            .as_ref()
            .is_some_and(|a| a.window == window);
        let buffered = self
            .live
            .frames
            .select(shown, delay)
            .filter(|_| captured)
            .cloned();
        let (frame, frames) = match buffered {
            Some(frame) => (frame, None),
            None => {
                let frame = self.first_frame(window)?;
                (frame.clone(), Some(vec![frame]))
            }
        };
        let geometry = self.platform.desktop.geometry(window).ok();
        let video = self.video_box(window);
        let region = region(&frame, geometry, video.as_ref());
        self.shots.taken += 1;
        let ticket = self.shots.taken;
        let path = self.reserve("png", window);
        self.save_picture(ticket, path, &frame, region, pressed);
        self.shots.pending.push(Pending {
            ticket,
            shot: Shot { frame, region },
            frames,
            capture: None,
        });
        Ok(())
    }

    fn first_frame(&self, window: u64) -> Result<RawFrame, CaptureError> {
        const FIRST_FRAME: Duration = Duration::from_secs(2);
        let (sink, events) = EventSink::channel(4);
        let session = self.platform.video.start(window, sink)?;
        let deadline = Instant::now() + FIRST_FRAME;
        let found = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match events.recv_timeout(left) {
                Ok(CaptureEvent::Video { at, format, pixels }) => {
                    break Ok(RawFrame {
                        at,
                        width: format.width,
                        height: format.height,
                        layout: format.layout,
                        pixels: pixels.into(),
                    });
                }
                Ok(CaptureEvent::Failed(error)) => break Err(error),
                Ok(_) => {}
                Err(_) => break Err(CaptureError::Platform("no picture arrived".into())),
            }
        };
        drop(events);
        stop(vec![session]);
        found
    }

    fn save_picture(
        &mut self,
        ticket: u64,
        path: PathBuf,
        frame: &RawFrame,
        region: PixelRect,
        pressed: Instant,
    ) {
        let clipboard = self.shell.clipboard.clone();
        let (frame, events) = (frame.clone(), self.events.clone());
        thread::spawn(move || {
            let saved = picture(&frame, region, &path, clipboard.as_ref());
            tracing::info!(elapsed = ?pressed.elapsed(), ok = saved.is_ok(), "screenshot written");
            let saved = saved.map(|()| path);
            events
                .send(Event::Done(Outcome::Screenshot { ticket, saved }))
                .ok();
        });
    }

    pub(super) fn save_root(&self) -> PathBuf {
        self.layout.pictures.join(&self.settings.save_root)
    }

    pub(super) fn screenshot_saved(&mut self, ticket: u64, saved: Result<PathBuf, String>) {
        let path = match saved {
            Ok(path) => path,
            Err(error) => {
                self.shots.pending.retain(|p| p.ticket != ticket);
                return self.report("スクリーンショットを保存できません", &error);
            }
        };
        let capture = self.record(CaptureKind::Screenshot, &path);
        if let Some(pending) = self.shots.pending.iter_mut().find(|p| p.ticket == ticket) {
            pending.capture = capture;
            if let Some(capture) = capture {
                self.shots.unfinished.insert(capture, false);
            }
        }
        self.notify(
            "スクリーンショットを保存しました",
            &path.display().to_string(),
            capture,
        );
    }

    pub(super) fn collect_candidates(&mut self, now: Duration) {
        let half_window = self.settings.candidate_window();
        for pending in &mut self.shots.pending {
            let selected = pending.shot.frame.at;
            if pending.frames.is_none() && now >= selected + half_window {
                let found = self
                    .live
                    .frames
                    .candidates(selected, half_window)
                    .into_iter()
                    .cloned()
                    .collect();
                pending.frames = Some(found);
            }
        }
        let ready = |p: &Pending| p.capture.is_some() && p.frames.is_some();
        let (complete, waiting) = self.shots.pending.drain(..).partition(ready);
        self.shots.pending = waiting;
        for pending in Vec::<Pending>::into_iter(complete) {
            self.cache(pending);
        }
    }

    fn cache(&mut self, pending: Pending) {
        let (Some(capture), Some(mut frames)) = (pending.capture, pending.frames) else {
            return;
        };
        if frames.is_empty() {
            frames.push(pending.shot.frame.clone());
        }
        let directory = self.layout.cache.join(capture.to_string());
        let shot = pending.shot;
        let events = self.events.clone();
        thread::spawn(move || {
            let written = write_candidates(&directory, &frames, shot.frame.at, shot.region)
                .map_err(|e| e.to_string());
            let outcome = Outcome::Cached {
                capture,
                directory,
                written,
            };
            events.send(Event::Done(outcome)).ok();
        });
    }

    pub(super) fn candidates_written(
        &mut self,
        capture: i64,
        directory: &Path,
        written: Result<u64, String>,
    ) {
        let cached = written.and_then(|bytes| {
            self.history
                .cache_candidates(capture, directory, bytes)
                .map_err(|e| e.to_string())
        });
        match cached {
            Ok(()) => self.evict_candidates(),
            Err(error) => self.report("候補フレームを保存できません", &error),
        }
        if self.shots.unfinished.remove(&capture) == Some(true) {
            self.open_ui(&Screen::Capture(capture));
        } else {
            self.edit_now(Some(capture));
        }
    }

    pub(super) fn open_capture_screen(&mut self, capture: i64) {
        match self.shots.unfinished.get_mut(&capture) {
            Some(requested) => *requested = true,
            None => self.open_ui(&Screen::Capture(capture)),
        }
    }

    pub(super) fn expire_candidates(&mut self, now: Duration) {
        const EXPIRY_CHECK: Duration = Duration::from_secs(60 * 60);
        if self.expired.is_some_and(|at| now < at + EXPIRY_CHECK) {
            return;
        }
        self.expired = Some(now);
        self.evict_candidates();
    }

    fn evict_candidates(&mut self) {
        let now = (self.clock)().timestamp_millis();
        match self.history.evict_candidates(CacheLimit::default(), now) {
            Ok(evicted) => self.discard(evicted),
            Err(error) => self.report("候補フレームを削除できません", &error.to_string()),
        }
    }

    pub(super) fn discard(&self, directories: Vec<PathBuf>) {
        if directories.is_empty() {
            return;
        }
        let events = self.events.clone();
        thread::spawn(move || {
            let removed = directories
                .iter()
                .try_for_each(std::fs::remove_dir_all)
                .map_err(|e| e.to_string());
            events.send(Event::Done(Outcome::Evicted(removed))).ok();
        });
    }
}

fn picture(
    frame: &RawFrame,
    region: PixelRect,
    path: &Path,
    clipboard: &dyn Clipboard,
) -> Result<(), String> {
    let pixels = rgb(frame, region).map_err(|e| e.to_string())?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    }
    write_png(&pixels, region.width, region.height, path).map_err(|e| e.to_string())?;
    clipboard.copy_image(region.width, region.height, &pixels)
}
