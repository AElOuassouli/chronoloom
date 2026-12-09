//! `not`: the instants outside a list of intervals.

use crate::primitives::interval::spans::normalized_spans;
use crate::primitives::{TimeIntervalEvent, Timestamp};

/// The instants of `[i64::MIN, i64::MAX)` that `intervals` does not cover,
/// normalized.
#[must_use]
pub fn not<T>(intervals: &[TimeIntervalEvent<T>]) -> Vec<TimeIntervalEvent<()>> {
    let spans = normalized_spans(intervals);
    let mut complement = Vec::with_capacity(spans.len() + 1);

    // The first instant not yet accounted for.
    let mut cursor = Timestamp::MIN;
    for span in &spans {
        // Normalized spans never touch, so every gap but the first one, before
        // the first span, is non-empty.
        if cursor < span.start() {
            complement.push(TimeIntervalEvent::raw(cursor, span.start()));
        }
        cursor = span.end();
    }
    if cursor < Timestamp::MAX {
        complement.push(TimeIntervalEvent::raw(cursor, Timestamp::MAX));
    }

    complement
}
