//! Recording intervals into an interval sequence: one at a time, or a batch in time
//! order, all or nothing.

use crate::primitives::{IntervalError, TimeIntervalEvent, Timestamp};
use crate::sequences::observation_time::ObservationTime;

use super::TimeIntervalSequence;

/// The bounds of an interval to record: its start, and its end, `None` while
/// it is not closed.
pub(crate) type Bounds = (Timestamp, Option<Timestamp>);

/// Put `intervals` in the time order they are recorded in: by start, and at
/// one start an interval not closed before one with an end, so `{5, Some(8)}`
/// follows `{5, None}`, which [`record_in_time_order`] reads as a span open
/// since 5 with `[5, 8)` recorded across that instant. Stable, so intervals
/// with one start and of one kind keep their order.
///
/// [`record_in_time_order`]: TimeIntervalSequence::record_in_time_order
pub(crate) fn sort_intervals(intervals: &mut [Bounds]) {
    intervals.sort_by_key(|&(start, end)| (start, end.is_some()));
}

impl TimeIntervalSequence {
    /// Record the interval from `start` to `end`, `None` while it is not
    /// closed.
    ///
    /// - `end` `None` opens a span at `start`, as [`start_at`];
    /// - `end` `Some` while a span is open and was (re-)opened at `start`
    ///   closes it, as [`end_at`];
    /// - any other `end` inserts the whole span, as [`insert`].
    ///
    /// ```
    /// use chronoloom::primitives::IntervalError;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let mut up = TimeIntervalSequence::new("up");
    /// up.record_interval(0, Some(5))?; // a whole span
    /// up.record_interval(10, None)?; // opened at 10
    /// assert_eq!(up.open_start(), Some(10));
    ///
    /// up.record_interval(10, Some(20))?; // closes the span opened at 10
    /// assert!(!up.is_open());
    /// let bounds: Vec<_> = up.iter().map(|span| span.bounds()).collect();
    /// assert_eq!(bounds, [(0, 5), (10, 20)]);
    ///
    /// assert_eq!(
    ///     up.record_interval(30, Some(30)),
    ///     Err(IntervalError::EndNotAfterStart { start: 30, end: 30 }),
    /// );
    /// # Ok::<(), IntervalError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The error of [`start_at`], [`end_at`] or [`insert`], whichever records
    /// the interval, and [`IntervalError::EndNotAfterStart`] for a whole span
    /// with `end <= start`. Nothing is changed then.
    ///
    /// [`end_at`]: TimeIntervalSequence::end_at
    /// [`insert`]: TimeIntervalSequence::insert
    /// [`start_at`]: TimeIntervalSequence::start_at
    pub fn record_interval(
        &mut self,
        start: Timestamp,
        end: Option<Timestamp>,
    ) -> Result<(), IntervalError> {
        match end {
            None => self.start_at(start),
            Some(end) if self.open.is_some_and(|open| open.since == start) => self.end_at(end),
            Some(end) => self.insert(TimeIntervalEvent::span(start, end)?),
        }
    }

    /// A copy of the spans that recording from `from` on can reach, with the
    /// open span, the observation time, the label and the unit.
    ///
    /// An interval starting at or after `from` can only reach the spans that
    /// end at or after it: a span merges with the spans ending at or after its
    /// start, and a start or an end reads only the last span.
    pub(crate) fn reachable_tail(&self, from: Timestamp) -> Self {
        let reached = self.spans.partition_point(|span| span.end() < from);
        let mut tail = Self::from_parts(
            self.label.clone(),
            self.spans[reached..].to_vec(),
            self.observation_time,
        );
        tail.open = self.open;
        tail.unit = self.unit;
        tail
    }

    /// The first refusal that recording `intervals`, in the order given,
    /// would meet, without changing the interval sequence.
    ///
    /// Every interval applies at or after the earliest start `from`, so they
    /// are tried on a copy of the [spans they can reach] alone.
    ///
    /// [spans they can reach]: TimeIntervalSequence::reachable_tail
    pub(crate) fn check_intervals(&self, intervals: &[Bounds]) -> Result<(), IntervalError> {
        let Some(from) = intervals.iter().map(|&(start, _)| start).min() else {
            return Ok(());
        };
        let mut tail = self.reachable_tail(from);
        tail.record_in_time_order(intervals)
    }

    /// Record `intervals`, in the order given, accepted by
    /// [`check_intervals`].
    ///
    /// # Panics
    ///
    /// If an interval is refused, which [`check_intervals`] rules out.
    ///
    /// [`check_intervals`]: TimeIntervalSequence::check_intervals
    pub(crate) fn add_intervals(&mut self, intervals: Vec<Bounds>) {
        self.record_in_time_order(&intervals)
            .expect("the intervals were checked before anything was recorded");
    }

    /// Record `intervals`, put in time order by [`sort_intervals`], each as
    /// [`record_interval`] records it, except at an instant where an interval
    /// not closed is followed by closed ones: the span is open since that
    /// instant, and recorded across it up to the furthest of their ends.
    ///
    /// Stops at the first refusal, leaving what was recorded before it.
    ///
    /// [`record_interval`]: TimeIntervalSequence::record_interval
    fn record_in_time_order(&mut self, intervals: &[Bounds]) -> Result<(), IntervalError> {
        let mut next = 0;
        while let Some(&(start, end)) = intervals.get(next) {
            next += 1;
            let across = match end {
                None => intervals[next..]
                    .iter()
                    .take_while(|&&(other, end)| other == start && end.is_some())
                    .count(),
                Some(_) => 0,
            };
            if across == 0 {
                self.record_interval(start, end)?;
                continue;
            }
            let ends = intervals[next..next + across]
                .iter()
                .filter_map(|&(_, end)| end);
            next += across;
            let mut recorded_until = start;
            for end in ends {
                if end <= start {
                    return Err(IntervalError::EndNotAfterStart { start, end });
                }
                recorded_until = recorded_until.max(end);
            }
            self.start_recorded_across(start, recorded_until)?;
        }
        Ok(())
    }

    /// Open a span at `at`, as [`start_at`] does, with `[at, recorded_until)`
    /// recorded across that instant: an end before `recorded_until` keeps
    /// that part. The observation time grows to hold it, as an insert grows
    /// it.
    ///
    /// # Errors
    ///
    /// As [`start_at`]. Nothing is changed then.
    ///
    /// [`start_at`]: TimeIntervalSequence::start_at
    fn start_recorded_across(
        &mut self,
        at: Timestamp,
        recorded_until: Timestamp,
    ) -> Result<(), IntervalError> {
        self.start_at(at)?;
        self.observation_time = ObservationTime::hull(
            self.observation_time,
            &[TimeIntervalEvent::raw(at, recorded_until)],
        );
        if let Some(open) = &mut self.open {
            open.recorded_until = recorded_until;
        }
        self.settle_open_span();
        Ok(())
    }
}
