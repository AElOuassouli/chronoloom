//! `transform`: the two ends of every interval moved by different offsets.

use crate::primitives::interval::spans::{absorb, normalized_spans, shift_bound};
use crate::primitives::{TimeIntervalEvent, Timestamp};

/// Every span `[s, e)` of `intervals`, normalized first, moved to
/// `[s + alpha, e + beta)`; a span whose bounds cross is dropped.
#[must_use]
pub fn transform<T>(
    intervals: &[TimeIntervalEvent<T>],
    alpha: Timestamp,
    beta: Timestamp,
) -> Vec<TimeIntervalEvent<()>> {
    let spans = normalized_spans(intervals);
    let mut transformed = Vec::with_capacity(spans.len());

    for span in spans {
        let start = shift_bound(span.start(), alpha);
        let end = shift_bound(span.end(), beta);

        // The bounds crossed, so the span narrowed away to nothing.
        if start < end {
            // Every start moved by the same amount, and saturating keeps their
            // order, so the spans arrive by start and only the last one can
            // reach a new one.
            absorb(&mut transformed, TimeIntervalEvent::raw(start, end));
        }
    }

    transformed
}
