//! Cutting a sequence of either shape to a range of time.

use std::ops::RangeBounds;

use crate::primitives::Timestamp;

use super::any_point_sequence::AnyPointSequence;
use super::sequence::Sequence;

impl Sequence {
    /// The part of the sequence inside `range`, as [`slice`] does for either
    /// shape.
    ///
    /// [`slice`]: crate::sequences::TimeIntervalSequence::slice
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        match self {
            Self::TimePoint(points) => Self::TimePoint(AnyPointSequence(
                points
                    .0
                    .slice_bounds((range.start_bound().cloned(), range.end_bound().cloned())),
            )),
            Self::TimeInterval(timeline) => Self::TimeInterval(timeline.slice(range)),
        }
    }
}
