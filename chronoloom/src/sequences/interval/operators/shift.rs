//! `shift` on a timeline.

use crate::primitives::interval::operators;
use crate::primitives::Timestamp;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;

/// Every span of `sequence` moved by `alpha`, as a timeline of `label`.
///
/// # Errors
///
/// [`OperatorError::OpenInterval`] when `sequence` is open.
pub fn shift(
    sequence: &TimeIntervalSequence,
    alpha: Timestamp,
    label: impl Into<String>,
) -> Result<TimeIntervalSequence, OperatorError> {
    let spans = operators::shift(closed_spans(sequence)?, alpha);
    Ok(TimeIntervalSequence::from_spans(label, spans))
}
