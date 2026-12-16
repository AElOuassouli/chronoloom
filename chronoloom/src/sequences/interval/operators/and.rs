//! `and` on two interval sequences.

use crate::primitives::interval::operators;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;
use super::result::observed_everywhere;

/// The instants active in both `first` and `second`, as an interval sequence of `label`.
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
    Ok(observed_everywhere(label, spans))
}
