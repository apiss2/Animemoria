use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    #[cfg(any(target_os = "macos", test))]
    #[error("audio buffers do not match the channel layout")]
    Audio,
    #[error("plane does not match its row layout")]
    Plane,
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

#[derive(Debug, Default)]
pub struct FrameLimiter {
    due: Duration,
}

impl FrameLimiter {
    const INTERVAL: Duration = Duration::from_nanos(16_666_667);
    const JITTER: Duration = Duration::from_millis(2);

    pub fn admits(&mut self, at: Duration) -> bool {
        let earliest = at + Self::JITTER;
        if earliest < self.due {
            return false;
        }
        let idle = at > self.due + Self::INTERVAL;
        self.due = if idle { at } else { self.due } + Self::INTERVAL;
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Plane<'a> {
    pub bytes: &'a [u8],
    pub row: usize,
    pub height: usize,
    pub stride: usize,
}

pub fn pack_rows(packed: &mut Vec<u8>, plane: Plane<'_>) -> Result<(), LayoutError> {
    let Plane {
        bytes,
        row,
        height,
        stride,
    } = plane;
    let length = stride
        .checked_mul(height)
        .filter(|&length| length <= bytes.len())
        .ok_or(LayoutError::Plane)?;
    if row == 0 || height == 0 || stride < row {
        return Err(LayoutError::Plane);
    }
    packed.reserve(row * height);
    for line in bytes[..length].chunks_exact(stride) {
        packed.extend_from_slice(&line[..row]);
    }
    Ok(())
}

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
    const TICK_NANOS: u64 = 100;
    Duration::from_nanos(ticks.saturating_mul(TICK_NANOS))
}

pub fn counter_to_time(counter: i64, per_second: i64) -> Option<Duration> {
    let nanos = u128::try_from(counter)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_div(u128::try_from(per_second).ok()?)?;
    Some(Duration::from_nanos(u64::try_from(nanos).ok()?))
}

#[cfg(any(windows, test))]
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
