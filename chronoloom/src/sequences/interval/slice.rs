//! Cutting an interval sequence to a range of time.

use std::ops::RangeBounds;

use crate::primitives::Timestamp;
use crate::sequences::observation_time::ObservationTime;

use super::TimeIntervalSequence;
use crate::primitives::interval::spans::intersection_spans;

impl TimeIntervalSequence {
    /// The part of the interval sequence inside `range`: its spans clipped to the range,
    /// its observation time narrowed to the range, and the same label.
    ///
    /// Spans are half-open, so the range is read as the instants it contains:
    /// `a..b` is `[a, b)`, `a..=b` is `[a, b + 1)`, and an unbounded side
    /// reaches `i64::MIN` or `i64::MAX`, as [`ObservationTime::everything`] does. The
    /// instant `i64::MAX` cannot be covered by a half-open span, so an
    /// inclusive end of `i64::MAX` reaches as far as an unbounded one. A
    /// reversed or empty range holds no instant: the result is empty and
    /// observed nowhere, rather than a panic. An open span stays open, cut at
    /// the range's end as the observation time is, and opened at the range's
    /// start when that is later. Sliced at or before the instant the open span
    /// was opened on, the result is closed: nothing observed is left of the
    /// open span.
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
