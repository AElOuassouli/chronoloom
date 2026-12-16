//! `transform` on an interval sequence.

use crate::primitives::interval::operators;
use crate::primitives::Timestamp;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;
use super::result::observed_everywhere;

/// Every span `[s, e)` of `sequence` turned into `[s + alpha, e + beta)`, as a
/// interval sequence of `label`.
///
/// # Errors
///
/// [`OperatorError::OpenInterval`] when `sequence` is open.
pub fn transform(
    sequence: &TimeIntervalSequence,
    alpha: Timestamp,
    beta: Timestamp,
    label: impl Into<String>,
) -> Result<TimeIntervalSequence, OperatorError> {
    let spans = operators::transform(closed_spans(sequence)?, alpha, beta);
    Ok(observed_everywhere(label, spans))
}
