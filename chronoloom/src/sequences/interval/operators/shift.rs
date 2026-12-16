//! `shift` on an interval sequence.

use crate::primitives::interval::operators;
use crate::primitives::Timestamp;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;
use super::result::observed_everywhere;

/// Every span of `sequence` moved by `alpha`, as an interval sequence of `label`.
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
    Ok(observed_everywhere(label, spans))
}
