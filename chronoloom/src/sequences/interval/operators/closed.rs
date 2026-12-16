//! The check every operator on interval sequences makes of its inputs.

use crate::primitives::TimeIntervalEvent;
use crate::sequences::{OperatorError, TimeIntervalSequence};

/// The spans of `sequence`, or [`OperatorError::OpenInterval`] naming its
/// label when it is open.
pub(super) fn closed_spans(
    sequence: &TimeIntervalSequence,
) -> Result<&[TimeIntervalEvent<()>], OperatorError> {
    if sequence.is_open() {
        Err(OperatorError::OpenInterval {
            label: sequence.label().to_owned(),
        })
    } else {
        Ok(sequence.as_slice())
    }
}
