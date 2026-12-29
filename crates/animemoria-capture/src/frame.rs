use std::time::Duration;

use crate::{FrameLimiter, LayoutError, Plane, SizeTracker, pack_rows};

const TICK_NANOS: u64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePlan {
    pub at: Duration,
    pub width: u32,
    pub height: u32,
    pub resized: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
pub struct FramePlanner {
    limiter: FrameLimiter,
    size: SizeTracker,
}

impl FramePlanner {
    pub fn plan(&mut self, ticks: i64, width: u32, height: u32) -> Option<FramePlan> {
        let at = ticks_to_time(u64::try_from(ticks).ok()?);
        let even = (width & !1, height & !1);
        if even.0 == 0 || even.1 == 0 || !self.limiter.admits(at) {
            return None;
        }
        Some(FramePlan {
            at,
            width: even.0,
            height: even.1,
            resized: self.size.changed(width, height).then_some((width, height)),
        })
    }
}

pub fn ticks_to_time(ticks: u64) -> Duration {
    Duration::from_nanos(ticks.saturating_mul(TICK_NANOS))
}

pub fn counter_to_time(counter: i64, per_second: i64) -> Option<Duration> {
    let nanos = u128::try_from(counter)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_div(u128::try_from(per_second).ok()?)?;
    Some(Duration::from_nanos(u64::try_from(nanos).ok()?))
}

pub fn pack_nv12(
    mapped: &[u8],
    pitch: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, LayoutError> {
    let chroma = pitch
        .checked_mul(height)
        .and_then(|start| mapped.get(start..))
        .ok_or(LayoutError::Plane)?;
    let mut packed = Vec::with_capacity(width.saturating_mul(height) / 2 * 3);
    for (bytes, rows) in [(mapped, height), (chroma, height / 2)] {
        let plane = Plane {
            bytes,
            row: width,
            height: rows,
            stride: pitch,
        };
        pack_rows(&mut packed, plane)?;
    }
    Ok(packed)
}
