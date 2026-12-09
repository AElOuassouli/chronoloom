//! `shift`: every interval moved by the same offset.

use crate::primitives::{TimeIntervalEvent, Timestamp};

use super::transform;

/// Every span `[s, e)` of `intervals` moved to `[s + alpha, e + alpha)`,
/// normalized.
#[must_use]
pub fn shift<T>(
    intervals: &[TimeIntervalEvent<T>],
    alpha: Timestamp,
) -> Vec<TimeIntervalEvent<()>> {
    // Saturation can squeeze a span to nothing at the ends of the range, so
    // the bounds can cross after all: that is the transform's rule.
    transform(intervals, alpha, alpha)
}
