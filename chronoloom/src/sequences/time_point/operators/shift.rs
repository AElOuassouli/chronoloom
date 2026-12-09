//! `shift` on a point sequence.

use crate::primitives::time_point::operators;
use crate::primitives::Timestamp;
use crate::sequences::TimePointSequence;

/// Every event of `sequence` moved by `alpha`, as a sequence of `label`.
#[must_use]
pub fn shift<T: Clone>(
    sequence: &TimePointSequence<T>,
    alpha: Timestamp,
    label: impl Into<String>,
) -> TimePointSequence<T> {
    TimePointSequence::from_events(label, operators::shift(sequence.as_slice(), alpha))
}
