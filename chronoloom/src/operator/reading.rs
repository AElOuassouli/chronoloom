//! What operators read from the streams of a system.

use std::collections::BTreeMap;

use crate::primitives::Timestamp;
use crate::processing::{Pattern, ProcessError};
use crate::sequences::Extent;
use crate::sequences::{DType, Sequence};
use crate::stream_system::StreamId;

/// Whether each point of a stream matches, in the stream's order, and where it
/// was observed.
pub(super) struct Marks<'a> {
    /// Each point's timestamp, and whether its value matches.
    pub(super) points: Vec<(Timestamp, bool)>,
    /// The instants the stream was observed over.
    pub(super) observed: &'a Extent,
}

/// The point sequence of `stream`, with the dtype of its points.
pub(super) fn points<'a>(
    stream: &StreamId,
    system: &'a BTreeMap<StreamId, Sequence>,
) -> Result<(&'a Sequence, DType), ProcessError> {
    let sequence = system.get(stream.as_str());
    match sequence.map(|sequence| (sequence, sequence.dtype())) {
        Some((points, Some(dtype))) => Ok((points, dtype)),
        Some((_, None)) => Err(ProcessError::NotPoints {
            stream: stream.clone(),
        }),
        None => Err(ProcessError::UnknownStream {
            stream: stream.clone(),
        }),
    }
}

/// The error for a pattern whose condition is over another value type than
/// `dtype`, the dtype of the points it reads.
pub(super) fn mismatch(pattern: &Pattern, dtype: DType) -> ProcessError {
    ProcessError::ValueTypeMismatch {
        stream: pattern.stream.clone(),
        expected: crate::processing::value_type_name(dtype),
        found: pattern.condition.value_type_name(),
    }
}

/// Which points of the stream a pattern reads match, and where it was observed.
pub(super) fn read<'a>(
    pattern: &Pattern,
    system: &'a BTreeMap<StreamId, Sequence>,
) -> Result<Marks<'a>, ProcessError> {
    let (points, dtype) = points(&pattern.stream, system)?;
    let marks = pattern
        .condition
        .marks(points)
        .ok_or_else(|| mismatch(pattern, dtype))?;

    Ok(Marks {
        points: marks,
        observed: points.observed(),
    })
}
