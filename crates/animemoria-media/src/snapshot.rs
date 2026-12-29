use std::sync::Arc;
use std::time::Duration;

use crate::shared::Shared;
use crate::{Clip, MediaError};

pub struct Snapshot {
    shared: Arc<Shared>,
    start: Duration,
    end: Duration,
}

impl Snapshot {
    pub(crate) fn new(shared: Arc<Shared>, start: Duration, end: Duration) -> Self {
        Self { shared, start, end }
    }

    /// Blocks until the encoder has delivered everything up to the requested end.
    /// Call it from a thread other than the one that feeds the recorder.
    pub fn wait(self, timeout: Duration) -> Result<Vec<Clip>, MediaError> {
        self.shared
            .wait_for(self.start, self.end, timeout)
            .ok_or(MediaError::NotCovered)?
            .map_err(MediaError::from)
    }
}
