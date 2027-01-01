use std::sync::atomic::{AtomicBool, Ordering};

use crate::CaptureError;

#[derive(Default)]
pub struct ScreenAccess {
    asked: AtomicBool,
    refused: AtomicBool,
}

impl ScreenAccess {
    #[cfg(target_os = "macos")]
    pub const fn new() -> Self {
        Self {
            asked: AtomicBool::new(false),
            refused: AtomicBool::new(false),
        }
    }

    pub fn query<T, E>(
        &self,
        granted: bool,
        ask: impl FnOnce(),
        query: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, CaptureError> {
        if !granted {
            self.retry();
            if !self.asked.swap(true, Ordering::SeqCst) {
                ask();
            }
            return Err(CaptureError::PermissionDenied);
        }
        if self.refused.load(Ordering::SeqCst) {
            return Err(CaptureError::PermissionDenied);
        }
        query().map_err(|_| {
            self.refused.store(true, Ordering::SeqCst);
            CaptureError::PermissionDenied
        })
    }

    pub fn retry(&self) {
        self.refused.store(false, Ordering::SeqCst);
    }
}
