//! The interval sequence every operator on interval sequences returns.

use crate::primitives::TimeIntervalEvent;
use crate::sequences::{ObservationTime, TimeIntervalSequence};

/// The interval sequence of `label` active over `spans`, closed, with no unit, and
/// observed over [`ObservationTime::everything`]: the operator decided every
/// instant, so nothing in it is unknown.
pub(super) fn observed_everywhere(
    label: impl Into<String>,
    spans: Vec<TimeIntervalEvent<()>>,
) -> TimeIntervalSequence {
    let mut result = TimeIntervalSequence::from_spans(label, spans);
    result.widen_observation_time(ObservationTime::everything());
    result
}
