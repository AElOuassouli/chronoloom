//! Recording [`Event`]s into a [`Sequence`] of either shape, all or nothing:
//! checked first, then recorded.

use crate::primitives::{Event, TimePointEvent, Value, ValueTypeError};
use crate::sequences::interval::{sort_intervals, Bounds};
use crate::sequences::{Sequence, SequenceError};

/// Declare [`Prepared`], one variant per listed dtype and one for intervals.
macro_rules! prepared_with {
    ([] $($variant:ident($value:ty),)*) => {
        /// Events checked against a [`Sequence`] and ready to record into it:
        /// the points converted to its value type, or the intervals in the
        /// time order they are recorded in.
        #[derive(Debug)]
        pub(crate) enum Prepared {
            $(
                $variant(Vec<TimePointEvent<$value>>),
            )*
            Intervals(Vec<Bounds>),
        }
    };
}

/// The body of [`Sequence::check_batch`] over the listed dtypes.
macro_rules! check_batch_with {
    ([$sequence:expr, $events:expr] $($variant:ident($value:ty),)*) => {
        match $sequence {
            $(Sequence::$variant(_) => points::<$value>($events).map(Prepared::$variant),)*
            Sequence::Interval(timeline) => {
                let mut intervals = intervals($events)?;
                sort_intervals(&mut intervals);
                timeline.check_intervals(&intervals)?;
                Ok(Prepared::Intervals(intervals))
            }
        }
    };
}

/// The body of [`Sequence::apply`] over the listed dtypes.
macro_rules! apply_with {
    ([$sequence:expr, $prepared:expr] $($variant:ident($value:ty),)*) => {
        match ($sequence, $prepared) {
            $((Sequence::$variant(sequence), Prepared::$variant(points)) => sequence.extend(points),)*
            (Sequence::Interval(timeline), Prepared::Intervals(intervals)) => {
                timeline.add_intervals(intervals);
            }
            (sequence, _) => panic!(
                "events prepared for another sequence were applied to `{}`",
                sequence.label()
            ),
        }
    };
}

crate::sequences::dtypes!(prepared_with,);

impl Sequence {
    /// Record one event: a point into a point sequence of its dtype, an
    /// interval into an interval sequence, as [`record_batch`] records a batch of one.
    ///
    /// # Errors
    ///
    /// As [`record_batch`]; nothing is changed then.
    ///
    /// [`record_batch`]: Sequence::record_batch
    pub fn record_event(&mut self, event: Event) -> Result<(), SequenceError> {
        self.record_batch([event])
    }

    /// Record `events`, all or nothing.
    ///
    /// Every event is checked before any is recorded: its shape, then the
    /// dtype of a point's value, in batch order. A point sequence then takes
    /// its points through its `Extend`, in one call, which reorders only when
    /// the arrivals broke the time order, so a batch of in-order points costs
    /// no sorting.
    ///
    /// An interval sequence records its intervals in time order, whatever the order
    /// they come in: by start, and at one start an interval not closed (an
    /// `end` of `None`) before one with an end, each as
    /// [`TimeIntervalSequence::record_interval`] records it, except that an
    /// interval not closed and intervals with an end starting at its instant,
    /// in one batch, are one span open since that instant, recorded across it
    /// up to the furthest of their ends. So `{5, None}` and `{5, Some(8)}`, in
    /// either order, give a span open since 5 that holds `[5, 8)` whatever
    /// its end; `{5, Some(8)}` alone is the closed span `[5, 8)`, or closes a
    /// span opened at 5 by an earlier batch; and `{0, Some(10)}` then
    /// `{10, None}` re-opens the span `[0, 10)` at 10.
    /// After putting them in time order, they are refused, and the whole batch
    /// with them, as `record_interval` would refuse them, so the refusal names
    /// the first instant in time order that fails, which may not be the first
    /// one in the batch. An interval inside an open span is refused, since
    /// only the last span may be open: with a span opened at 0 and not
    /// closed, `{5, Some(8)}` comes while it is open.
    ///
    /// A span not closed yet is known active over the interval sequence's observation time from
    /// its start on, and unknown after it (see [open
    /// spans][open]).
    ///
    /// ```
    /// use chronoloom::primitives::{Event, IntervalError, TimePointEvent, Value};
    /// use chronoloom::sequences::{SequenceError, TimeIntervalSequence, TimePointSequence};
    /// use chronoloom::Sequence;
    ///
    /// let mut temperature = Sequence::from(TimePointSequence::<f64>::new("temperature"));
    /// temperature.record_batch([
    ///     Event::Point(TimePointEvent::new(11, Value::from(21.7))),
    ///     Event::Point(TimePointEvent::new(10, Value::from(21.5))),
    /// ])?;
    /// let times: Vec<i64> = temperature.as_time_point::<f64>().unwrap().iter().map(|e| e.timestamp()).collect();
    /// assert_eq!(times, [10, 11]);
    ///
    /// let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    /// up.record_batch([
    ///     Event::Interval { start: 10, end: None },
    ///     Event::Interval { start: 0, end: Some(10) },
    /// ])?;
    /// assert_eq!(up.as_time_interval().unwrap().open_start(), Some(0));
    ///
    /// // Inside the span opened at 10: refused, and nothing is recorded.
    /// let before = up.clone();
    /// assert_eq!(
    ///     up.record_batch([
    ///         Event::Interval { start: 30, end: Some(40) },
    ///         Event::Interval { start: 20, end: Some(25) },
    ///     ]),
    ///     Err(SequenceError::Interval(IntervalError::AfterOpenSpan { open: 10, start: 20 })),
    /// );
    /// assert_eq!(up, before);
    /// # Ok::<(), SequenceError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Nothing is changed when it returns one of these:
    ///
    /// - [`SequenceError::ShapeMismatch`] for the first point into a
    ///   interval sequence, or interval into a point sequence, in batch order;
    /// - [`SequenceError::DTypeMismatch`] for the first point whose value is
    ///   of another dtype than the sequence's, in batch order;
    /// - [`SequenceError::Interval`] when an interval sequence refuses an interval,
    ///   naming the first instant in time order that fails.
    ///
    /// [`TimeIntervalSequence::record_interval`]: crate::sequences::TimeIntervalSequence::record_interval
    /// [open]: crate::sequences::TimeIntervalSequence#an-open-last-span
    pub fn record_batch(
        &mut self,
        events: impl IntoIterator<Item = Event>,
    ) -> Result<(), SequenceError> {
        let prepared = self.check_batch(events.into_iter().collect())?;
        self.apply(prepared);
        Ok(())
    }

    /// `events` checked against this sequence and made ready to record, as
    /// [`record_batch`] checks them, without changing the sequence.
    ///
    /// # Errors
    ///
    /// As [`record_batch`].
    ///
    /// [`record_batch`]: Sequence::record_batch
    pub(crate) fn check_batch(&self, events: Vec<Event>) -> Result<Prepared, SequenceError> {
        crate::sequences::dtypes!(check_batch_with, self, events)
    }

    /// Record `prepared`, made by [`check_batch`] on this sequence as it is.
    ///
    /// # Panics
    ///
    /// If `prepared` was made for a sequence of another shape or dtype, or
    /// the interval sequence changed since, which callers rule out.
    ///
    /// [`check_batch`]: Sequence::check_batch
    pub(crate) fn apply(&mut self, prepared: Prepared) {
        crate::sequences::dtypes!(apply_with, self, prepared);
    }
}

/// The points of `events` as points of `T`.
fn points<T>(events: Vec<Event>) -> Result<Vec<TimePointEvent<T>>, SequenceError>
where
    T: TryFrom<Value, Error = ValueTypeError>,
{
    events
        .into_iter()
        .map(|event| match event {
            Event::Point(point) => {
                let (timestamp, value) = point.into_parts();
                T::try_from(value)
                    .map(|value| TimePointEvent::new(timestamp, value))
                    .map_err(|error| SequenceError::DTypeMismatch {
                        expected: error.expected,
                        found: error.found,
                    })
            }
            Event::Interval { .. } => Err(SequenceError::ShapeMismatch),
        })
        .collect()
}

/// The bounds of the intervals of `events`, in batch order.
fn intervals(events: Vec<Event>) -> Result<Vec<Bounds>, SequenceError> {
    events
        .into_iter()
        .map(|event| match event {
            Event::Interval { start, end } => Ok((start, end)),
            Event::Point(_) => Err(SequenceError::ShapeMismatch),
        })
        .collect()
}
