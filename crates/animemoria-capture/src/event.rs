use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Duration;

use animemoria_media::VideoFormat;

use crate::CaptureError;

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
    const FULL_QUEUE_PAUSE: Duration = Duration::from_millis(1);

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
            thread::sleep(Self::FULL_QUEUE_PAUSE);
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
