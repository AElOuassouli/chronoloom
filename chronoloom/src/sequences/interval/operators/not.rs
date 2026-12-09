//! `not` on a timeline.

use crate::primitives::interval::operators;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;

/// The instants of `[i64::MIN, i64::MAX)` inactive in `sequence`, as a
/// timeline of `label`.
///
/// # Errors
///
/// [`OperatorError::OpenInterval`] when `sequence` is open.
pub fn not(
    sequence: &TimeIntervalSequence,
    label: impl Into<String>,
) -> Result<TimeIntervalSequence, OperatorError> {
    let spans = operators::not(closed_spans(sequence)?);
    Ok(TimeIntervalSequence::from_spans(label, spans))
}
