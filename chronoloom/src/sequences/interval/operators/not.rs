//! `not` on an interval sequence.

use crate::primitives::interval::operators;
use crate::sequences::{OperatorError, TimeIntervalSequence};

use super::closed::closed_spans;
use super::result::observed_everywhere;

/// The instants of `[i64::MIN, i64::MAX)` inactive in `sequence`, as a
/// interval sequence of `label`.
///
/// # Errors
///
/// [`OperatorError::OpenInterval`] when `sequence` is open.
pub fn not(
    sequence: &TimeIntervalSequence,
    label: impl Into<String>,
) -> Result<TimeIntervalSequence, OperatorError> {
    let spans = operators::not(closed_spans(sequence)?);
    Ok(observed_everywhere(label, spans))
}
