use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::{Clip, FragmentRing, RingError, clips};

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
        (!waited.timed_out()).then(|| clips::range(&state.ring, start, end))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
