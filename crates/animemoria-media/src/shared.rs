use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::{ClipInfo, CropRatio, FragmentRing, MediaError, RingError};

struct State {
    ring: FragmentRing,
    live: bool,
}

pub(crate) struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    pub fn new(retain: Duration, max_bytes: usize) -> Self {
        Self {
            state: Mutex::new(State {
                ring: FragmentRing::new(retain, max_bytes),
                live: false,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn begin_segment(&self, offset: Duration, width: u32, height: u32) {
        self.state().ring.begin_segment(offset, width, height);
    }

    pub fn reframe(&self, crop: Option<CropRatio>) {
        self.state().ring.reframe(crop);
    }

    pub fn open(&self) {
        self.state().live = true;
    }

    pub fn close(&self) {
        self.state().live = false;
        self.changed.notify_all();
    }

    pub fn push(&self, bytes: &[u8]) -> Result<(), RingError> {
        let result = self.state().ring.push(bytes);
        self.changed.notify_all();
        result
    }

    pub fn byte_len(&self) -> usize {
        self.state().ring.byte_len()
    }

    pub fn wait_for(
        &self,
        start: Duration,
        end: Duration,
        timeout: Duration,
    ) -> Option<std::io::Result<Vec<Clip>>> {
        let pending =
            |state: &mut State| state.live && state.ring.covered_until().is_none_or(|c| c < end);
        let (state, waited) = self
            .changed
            .wait_timeout_while(self.state(), timeout, pending)
            .unwrap_or_else(PoisonError::into_inner);
        (!waited.timed_out()).then(|| range(&state.ring, start, end))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Snapshot {
    shared: Arc<Shared>,
    start: Duration,
    end: Duration,
}

impl Snapshot {
    pub(crate) fn new(shared: Arc<Shared>, start: Duration, end: Duration) -> Self {
        Self { shared, start, end }
    }

    pub fn wait(self, timeout: Duration) -> Result<Vec<Clip>, MediaError> {
        self.shared
            .wait_for(self.start, self.end, timeout)
            .ok_or(MediaError::NotCovered)?
            .map_err(MediaError::from)
    }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub info: ClipInfo,
    pub bytes: Vec<u8>,
}

struct Collector(Rc<RefCell<Vec<Clip>>>);

impl Write for Collector {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(clip) = self.0.borrow_mut().last_mut() {
            clip.bytes.extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn collector(clips: &Rc<RefCell<Vec<Clip>>>) -> impl FnMut(ClipInfo) -> io::Result<Collector> {
    let clips = clips.clone();
    move |info| {
        clips.borrow_mut().push(Clip {
            info,
            bytes: Vec::new(),
        });
        Ok(Collector(clips.clone()))
    }
}

fn range(ring: &FragmentRing, start: Duration, end: Duration) -> io::Result<Vec<Clip>> {
    let clips = Rc::default();
    ring.write_range(start, end, collector(&clips))?;
    Ok(clips.take())
}
