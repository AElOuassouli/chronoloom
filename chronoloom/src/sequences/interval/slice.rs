//! Cutting a timeline to a range of time.

use std::ops::RangeBounds;

use crate::primitives::Timestamp;
use crate::sequences::observation_time::ObservationTime;

use super::operations::intersection_spans;
use super::TimeIntervalSequence;

impl TimeIntervalSequence {
    /// The part of the timeline inside `range`: its spans clipped to the range,
    /// its observation time narrowed to the range, and the same label.
    ///
    /// Spans are half-open, so the range is read as the instants it contains:
    /// `a..b` is `[a, b)`, `a..=b` is `[a, b + 1)`, and an unbounded side
    /// reaches `i64::MIN` or `i64::MAX`, as [`ObservationTime::everything`] does. The
    /// instant `i64::MAX` cannot be covered by a half-open span, so an
    /// inclusive end of `i64::MAX` reaches as far as an unbounded one. A
    /// reversed or empty range holds no instant: the result is empty and
    /// observed nowhere, rather than a panic. An open span stays open, cut at
    /// the range's end as the observation time is. Sliced before the open span's start,
    /// the result is open and stores none of it, and a later
    /// [`end_at`](TimeIntervalSequence::end_at) adds `[start, end)` back.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let window = ObservationTime::of_range(&range);
        let observation_time = ObservationTime::shared(self.observation_time, window);

        let mut sliced = Self::from_parts(
            self.label.clone(),
            intersection_spans(&self.spans, window.map(ObservationTime::span).as_slice()),
            observation_time,
        );
        sliced.open = self.open;
        sliced.unit = self.unit;
        sliced.clip();
        sliced
    }
}
