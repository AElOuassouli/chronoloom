//! `and`: the instants in both, for a pair of intervals and for lists of them.

use crate::primitives::interval::spans::{intersection_spans, normalized_spans};
use crate::primitives::TimeIntervalEvent;

impl<T> TimeIntervalEvent<T> {
    /// The span where both intervals are active, or `None` where they never
    /// are.
    ///
    /// Because intervals are half-open, two that merely touch share no instant
    /// and so do not intersect — `[0, 5)` ends just before `[5, 9)` begins.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    ///
    /// let a = TimeIntervalEvent::new(0, 5, "a")?;
    /// let b = TimeIntervalEvent::new(3, 9, "b")?;
    ///
    /// assert_eq!(a.intersection(&b), Some(TimeIntervalEvent::span(3, 5)?));
    ///
    /// let touching = TimeIntervalEvent::new(5, 9, "c")?;
    /// assert_eq!(a.intersection(&touching), None);
    ///
    /// let apart = TimeIntervalEvent::new(20, 30, "d")?;
    /// assert_eq!(a.intersection(&apart), None);
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn intersection<U>(&self, other: &TimeIntervalEvent<U>) -> Option<TimeIntervalEvent<()>> {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);

        (start < end).then(|| TimeIntervalEvent::raw(start, end))
    }
}

/// The instants covered by both `first` and `second`, normalized.
#[must_use]
pub fn and<T, U>(
    first: &[TimeIntervalEvent<T>],
    second: &[TimeIntervalEvent<U>],
) -> Vec<TimeIntervalEvent<()>> {
    intersection_spans(&normalized_spans(first), &normalized_spans(second))
}
