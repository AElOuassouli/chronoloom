//! `or` on point sequences.

use crate::primitives::time_point::operators::{self, SameValue, SeveralValuesError};
use crate::primitives::TimePointEvent;
use crate::sequences::{ObservationTime, TimePointSequence};

/// One point at each instant where any sequence of `sequences` has a
/// point, carrying the one value present there, as a sequence of `label`
/// observed over [`ObservationTime::everything`].
///
/// # Errors
///
/// [`SeveralValuesError`] at the first instant where the values present
/// across the sequences are not all the [same value](SameValue).
pub fn or<T: Clone + SameValue>(
    sequences: &[&TimePointSequence<T>],
    label: impl Into<String>,
) -> Result<TimePointSequence<T>, SeveralValuesError> {
    let slices: Vec<&[TimePointEvent<T>]> = sequences
        .iter()
        .map(|sequence| sequence.as_slice())
        .collect();
    let mut result = TimePointSequence::from_events(label, operators::or(&slices)?);
    // Widened, not set: a point at `i64::MAX` is kept.
    result.widen_observation_time(ObservationTime::everything());
    Ok(result)
}
