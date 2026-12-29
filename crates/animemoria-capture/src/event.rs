use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Duration;

use animemoria_media::VideoFormat;

use crate::CaptureError;

const FULL_QUEUE_PAUSE: Duration = Duration::from_millis(1);

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureEvent {
    Video {
        at: Duration,
        format: VideoFormat,
        pixels: Vec<u8>,
    },
    Resized {
        at: Duration,
        width: u32,
        height: u32,
    },
    Audio {
        at: Duration,
        samples: Vec<u8>,
    },
    Closed,
    Failed(CaptureError),
}

#[derive(Clone)]
pub struct EventSink {
    events: SyncSender<CaptureEvent>,
    stopped: Arc<AtomicBool>,
}

impl EventSink {
    pub fn channel(capacity: usize) -> (Self, Receiver<CaptureEvent>) {
        let (events, queue) = sync_channel(capacity);
        let sink = Self {
            events,
            stopped: Arc::default(),
        };
        (sink, queue)
    }

    pub fn send(&self, mut event: CaptureEvent) -> bool {
        while !self.stopped() {
            match self.events.try_send(event) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => return false,
                Err(TrySendError::Full(refused)) => event = refused,
            }
            thread::sleep(FULL_QUEUE_PAUSE);
        }
        false
    }

    pub fn session(&self) -> Self {
        Self {
            events: self.events.clone(),
            stopped: Arc::default(),
        }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default)]
pub struct SizeTracker(Option<(u32, u32)>);

impl SizeTracker {
    pub fn changed(&mut self, width: u32, height: u32) -> bool {
        self.0
            .replace((width, height))
            .is_some_and(|previous| previous != (width, height))
    }
}

const FRAME_INTERVAL: Duration = Duration::from_nanos(16_666_667);
const FRAME_JITTER: Duration = Duration::from_millis(2);

#[derive(Debug, Default)]
pub struct FrameLimiter {
    due: Duration,
}

impl FrameLimiter {
    pub fn admits(&mut self, at: Duration) -> bool {
        let earliest = at + FRAME_JITTER;
        if earliest < self.due {
            return false;
        }
        let idle = at > self.due + FRAME_INTERVAL;
        self.due = if idle { at } else { self.due } + FRAME_INTERVAL;
        true
    }
}
