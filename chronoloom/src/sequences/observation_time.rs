//! The observation time of a sequence: the instants it was observed over.

use core::ops::{Bound, RangeBounds};

use crate::primitives::{IntervalError, TimeIntervalEvent, Timestamp};

/// The observation time of a sequence, `T_obs = [t_start, t_end)`: the
/// half-open span of instants over which the sequence was observed, with
/// `t_start < t_end`. Its **duration** is `t_end − t_start`: points at 2 and 7
/// are observed over `[2, 8)`, a duration of 6, since a point covers one tick
/// `[t, t + 1)` and the observation time ends after the last event, not at it.
///
/// A timeline with no span after `t` reads as "inactive after `t`", whether the
/// dataset stopped, the sensor was offline, or the data has not arrived yet.
/// The observation time says which, so an instant takes one of three values:
///
/// - **active**: the sequence holds an event there;
/// - **inactive**: inside `T_obs`, with no event, so known inactive;
/// - **unknown**: outside `T_obs`, where the sequence says nothing.
///
/// Every [`TimeIntervalSequence`] and [`TimePointSequence`] carries an
/// `Option<ObservationTime>`, `None` when no instant was observed. Its
/// `is_observed` tells inactive from unknown, where `contains` and `at` keep
/// answering only whether the instant is active.
///
/// `T_obs` is a single span, so every instant between two observed ones is
/// observed too. A new sequence is observed over no instant, and its
/// observation time grows from its data: it is the hull of every event
/// recorded, the smallest span holding them all, so a sequence that never
/// mentions its observation time is unknown before its first event and after
/// its last one. [`ObservationTime::everything`] says "observed always", for a
/// sequence given it with `with_observation_time`. The instant [`i64::MAX`] is
/// outside every observation time, since the span is half-open.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::{ObservationTime, TimeIntervalSequence};
///
/// let stopped_at_ten = ObservationTime::new(0, 10)?;
/// assert_eq!(stopped_at_ten.duration(), 10);
/// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(2, 5)?])
///     .with_observation_time(stopped_at_ten);
///
/// // Inactive and unknown both read as "not active", and only one is known.
/// assert!(!up.contains(7) && up.is_observed(7));
/// assert!(!up.contains(20) && !up.is_observed(20));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # Data stays inside the observation time
///
/// A sequence never holds data outside its observation time.
/// `with_observation_time` sets it and cuts the data to it, spans clipped and
/// points dropped, while inserting an event outside it **grows** it to the
/// hull of both, because an event is evidence that its instant was observed:
/// the instants between the old `T_obs` and the event become known inactive.
/// "Known inactive" is therefore provisional: inside `T_obs`, no data reads as
/// inactive, and an event recorded late, out of order, revises it to active
/// (points at 2 and 7, then a point at 5).
/// A point at `t` adds `[t, t + 1)`, and a point at `i64::MAX` adds nothing; a
/// closed span adds itself. The open span of a timeline is no exception: a
/// start at `at` adds `[at, at + 1)`, and the open span is stored up to
/// `t_end`, unknown after it. Moving `t_end` later extends the open span to
/// the new end, until an end closes it and grows `T_obs` to the closed span.
///
/// A point stamped `i64::MAX` is the one exception: no observation time can
/// cover it, yet inserting it keeps it, and so does widening the observation
/// time (a stream system does that when its observation time grows). Narrowing
/// drops it, like any event outside: `with_observation_time` and `observe`
/// drop it, and `slice` keeps it only when the range reaches `i64::MAX`.
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::{ObservationTime, TimePointSequence};
///
/// let mut readings = TimePointSequence::new("readings");
/// assert_eq!(readings.observation_time(), None);
///
/// readings.insert(TimePointEvent::new(2, 1.5));
/// readings.insert(TimePointEvent::new(7, 1.8));
/// assert_eq!(readings.observation_time(), Some(ObservationTime::new(2, 8)?));
///
/// // Between the two points: no event, and known so.
/// assert!(readings.get(5).is_empty() && readings.is_observed(5));
/// assert!(!readings.is_observed(9));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # Operations
///
/// For operands `a` and `b` observed over `Ta` and `Tb`, each result is
/// observed over one span, or no instant, and its spans are cut to it:
///
/// | Operation | Observed over |
/// |---|---|
/// | `a ∪ b`, `a ∩ b`, `a \ b`, `a △ b` | `Ta ∩ Tb` |
/// | `a.complement()` | `Ta`, and it is active on `Ta \ a` |
/// | `a.transform(alpha, beta)` | the instants whose whole window lies in `Ta` |
///
/// Observation times that do not overlap give a result observed over no
/// instant. A transform reads, at `t`, the window from `t - max(alpha, beta)`
/// to `t - min(alpha, beta)`, so it is observed over
/// `[s + max(alpha, beta), e + min(alpha, beta))` for `Ta = [s, e)`, or no
/// instant when that is empty. Bounds at `i64::MIN` and `i64::MAX` stay where
/// they are when an observation time is shifted, so
/// [`ObservationTime::everything`] stays everything.
///
/// [`TimeIntervalSequence`]: crate::sequences::TimeIntervalSequence
/// [`TimePointSequence`]: crate::sequences::TimePointSequence
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObservationTime {
    /// `t_start`, the first instant observed.
    start: Timestamp,
    /// `t_end`, the first instant after `t_start` that is not observed.
    end: Timestamp,
}

impl ObservationTime {
    /// The observation time `[start, end)`.
    ///
    /// # Errors
    ///
    /// [`IntervalError::EndNotAfterStart`] when `start >= end`, which would
    /// observe no instant.
    pub const fn new(start: Timestamp, end: Timestamp) -> Result<Self, IntervalError> {
        match Self::between(start, end) {
            Some(observation_time) => Ok(observation_time),
            None => Err(IntervalError::EndNotAfterStart { start, end }),
        }
    }

    /// Every instant, as `[i64::MIN, i64::MAX)`: observed always, nothing
    /// is unknown.
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            start: Timestamp::MIN,
            end: Timestamp::MAX,
        }
    }

    /// `t_start`, the first instant observed.
    #[must_use]
    pub const fn start(&self) -> Timestamp {
        self.start
    }

    /// `t_end`, the end of the half-open span, itself not observed.
    #[must_use]
    pub const fn end(&self) -> Timestamp {
        self.end
    }

    /// The duration `t_end − t_start`, saturating at `i64::MAX`, as it does
    /// for [`ObservationTime::everything`].
    #[must_use]
    pub const fn duration(&self) -> Timestamp {
        self.end.saturating_sub(self.start)
    }

    /// Whether `timestamp` is observed: `t_start <= timestamp < t_end`.
    #[must_use]
    pub const fn contains(&self, timestamp: Timestamp) -> bool {
        self.start <= timestamp && timestamp < self.end
    }

    /// The observation time as a span, to cut spans to it.
    pub(crate) const fn span(self) -> TimeIntervalEvent<()> {
        TimeIntervalEvent::raw(self.start, self.end)
    }

    /// The instants of `[start, end)`, or `None` when `start >= end`.
    pub(crate) const fn between(start: Timestamp, end: Timestamp) -> Option<Self> {
        if start < end {
            Some(Self { start, end })
        } else {
            None
        }
    }

    /// The instants of `range`, or `None` when it has none.
    ///
    /// Unbounded sides reach [`Timestamp::MIN`] and [`Timestamp::MAX`], as in
    /// [`ObservationTime::everything`]. The instant `i64::MAX` is outside every
    /// observation time, so `..=i64::MAX` covers what `..` does. A range with
    /// no instant in it, reversed ones included, gives `None`.
    pub(crate) fn of_range(range: &impl RangeBounds<Timestamp>) -> Option<Self> {
        let start = match range.start_bound() {
            Bound::Included(&timestamp) => timestamp,
            Bound::Excluded(&timestamp) => timestamp.saturating_add(1),
            Bound::Unbounded => Timestamp::MIN,
        };
        let end = match range.end_bound() {
            Bound::Included(&timestamp) => timestamp.saturating_add(1),
            Bound::Excluded(&timestamp) => timestamp,
            Bound::Unbounded => Timestamp::MAX,
        };
        Self::between(start, end)
    }

    /// The instants observed by both, or `None` when they do not overlap.
    pub(crate) fn intersection(&self, other: &Self) -> Option<Self> {
        Self::between(self.start.max(other.start), self.end.min(other.end))
    }

    /// The instants both optional observation times observe.
    pub(crate) fn shared(first: Option<Self>, second: Option<Self>) -> Option<Self> {
        first
            .zip(second)
            .and_then(|(first, second)| first.intersection(&second))
    }

    /// The smallest span holding both optional observation times, `None`
    /// only when both are.
    pub(crate) fn joined(first: Option<Self>, second: Option<Self>) -> Option<Self> {
        Self::hull(first, second.map(Self::span).as_slice())
    }

    /// The optional observation time as text: `[start, end)`, or `no instant`
    /// for `None`.
    pub(crate) fn describe(observation_time: Option<Self>) -> String {
        observation_time.map_or_else(
            || "no instant".to_owned(),
            |observed| format!("[{}, {})", observed.start, observed.end),
        )
    }

    /// Whether the span `[start, end)` lies inside the observation time.
    pub(crate) const fn covers(&self, start: Timestamp, end: Timestamp) -> bool {
        self.start <= start && end <= self.end
    }

    /// The hull of `observation_time` and every span of `spans`: the smallest
    /// span holding them all, `None` only when there is none of either.
    pub(crate) fn hull(
        observation_time: Option<Self>,
        spans: &[TimeIntervalEvent<()>],
    ) -> Option<Self> {
        spans.iter().fold(observation_time, |hull, span| {
            let (start, end) = match hull {
                Some(hull) => (hull.start.min(span.start()), hull.end.max(span.end())),
                None => span.bounds(),
            };
            Self::between(start, end)
        })
    }

    /// The observation time `[s, e)` moved to `[s + lower, e + upper)`, or
    /// `None` when nothing is left of it.
    ///
    /// Bounds at the limits of the timestamp range stand for "without end",
    /// so they stay put, and any other bound saturates rather than overflows.
    pub(crate) fn shifted(&self, lower: Timestamp, upper: Timestamp) -> Option<Self> {
        Self::between(shift_bound(self.start, lower), shift_bound(self.end, upper))
    }
}

/// Move `bound` by `shift`, clamped to the timestamp range, except that the
/// limits of the range stay where they are.
pub(crate) fn shift_bound(bound: Timestamp, shift: Timestamp) -> Timestamp {
    if bound == Timestamp::MIN || bound == Timestamp::MAX {
        bound
    } else {
        bound.saturating_add(shift)
    }
}
