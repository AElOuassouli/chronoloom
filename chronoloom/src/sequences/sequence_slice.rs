//! Cutting a sequence of either shape to a range of time.

use std::ops::RangeBounds;

use crate::primitives::Timestamp;

use super::sequence::{match_sequence, Sequence};

impl Sequence {
    /// The part of the sequence inside `range`, as [`slice`] does for either
    /// shape.
    ///
    /// [`slice`]: crate::sequences::TimeIntervalSequence::slice
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        match_sequence!(
            self,
            points => Self::from(points.slice(range)),
            timeline => Self::from(timeline.slice(range))
        )
    }
}
