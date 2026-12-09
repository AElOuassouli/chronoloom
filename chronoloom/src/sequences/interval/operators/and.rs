//! `and` on two timelines.

use crate::primitives::interval::operators;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;

/// The instants active in both `first` and `second`, as a timeline of `label`.
///
/// # Errors
///
/// [`OperatorError::OpenInterval`] when either input is open, naming the
/// first open one.
pub fn and(
    first: &TimeIntervalSequence,
    second: &TimeIntervalSequence,
    label: impl Into<String>,
) -> Result<TimeIntervalSequence, OperatorError> {
    let spans = operators::and(closed_spans(first)?, closed_spans(second)?);
    Ok(TimeIntervalSequence::from_spans(label, spans))
}
