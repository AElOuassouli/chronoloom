//! `state_active_between` on point sequences.

use crate::primitives::time_point::operators;
use crate::sequences::{ObservationTime, TimeIntervalSequence, TimePointSequence};

/// The spans from each point of `start` to the next point of `end`, as an
/// interval sequence of `label`, closed, with no unit, observed over
/// [`ObservationTime::everything`]; the values are not read.
///
/// The spans are those of
/// [`primitives::time_point::operators::state_active_between`]: a span still
/// open after the last point is dropped.
///
/// [`primitives::time_point::operators::state_active_between`]: operators::state_active_between
#[must_use]
pub fn state_active_between<S, E>(
    start: &TimePointSequence<S>,
    end: &TimePointSequence<E>,
    label: impl Into<String>,
) -> TimeIntervalSequence {
    let spans = operators::state_active_between(start.as_slice(), end.as_slice());
    let mut result = TimeIntervalSequence::from_spans(label, spans);
    result.widen_observation_time(ObservationTime::everything());
    result
}
