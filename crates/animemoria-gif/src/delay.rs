use std::time::Duration;

const UNIT_NANOS: u128 = 10_000_000;
const SHORTEST: u128 = 2;

pub fn delays(shown: &[Duration]) -> Vec<u16> {
    let mut wanted = 0;
    let mut given = 0;
    shown
        .iter()
        .map(|span| {
            wanted += span.as_nanos();
            let due = (wanted + UNIT_NANOS / 2) / UNIT_NANOS;
            let delay = due.saturating_sub(given).max(SHORTEST);
            let delay = u16::try_from(delay).unwrap_or(u16::MAX);
            given += u128::from(delay);
            delay
        })
        .collect()
}
