//! `shift` on a point sequence.

use crate::primitives::time_point::operators;
use crate::primitives::Timestamp;
use crate::sequences::{ObservationTime, TimePointSequence};

/// Every event of `sequence` moved by `alpha`, as a sequence of `label`
/// observed over [`ObservationTime::everything`].
#[must_use]
pub fn shift<T: Clone>(
    sequence: &TimePointSequence<T>,
    alpha: Timestamp,
    label: impl Into<String>,
) -> TimePointSequence<T> {
    let mut result =
        TimePointSequence::from_events(label, operators::shift(sequence.as_slice(), alpha));
    // Widened, not set: an event moved onto `i64::MAX` is kept.
    result.widen_observation_time(ObservationTime::everything());
    result
}
