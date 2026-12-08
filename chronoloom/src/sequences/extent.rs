//! The instants over which a sequence was observed.

use core::ops::{Bound, RangeBounds};

use crate::primitives::{TimeIntervalEvent, Timestamp};

/// The instants over which a sequence was observed: one half-open span
/// `[start, end)`, or no instant at all.
///
/// A timeline with no span after `t` reads as "inactive after `t`", whether the
/// dataset stopped, the sensor was offline, or the data has not arrived yet.
/// The extent says which: inside it the sequence speaks, so an instant with no
/// span is known inactive; outside it the sequence says nothing, so the instant
/// is *unknown*. Every [`TimeIntervalSequence`] and [`TimePointSequence`]
/// carries one, and `is_observed` tells inactive from unknown, where `contains`
/// and `at` keep answering only whether the instant is active.
///
/// The extent is a single span, so every instant between two observed ones is
/// observed too. A new sequence is observed over no instant,
/// [`Extent::nothing`], and its extent grows from its data: it is the smallest
/// span holding every event recorded, so a sequence that never mentions its
/// extent is unknown before its first event and after its last one.
/// [`Extent::everything`] says "observed always", for a sequence given it with
/// `with_observed`. The instant [`i64::MAX`] is outside every extent, since the
/// span is half-open, and a point event stamped there is kept although no
/// extent covers it.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::{Extent, TimeIntervalSequence};
///
/// let stopped_at_ten = Extent::from_spans(vec![TimeIntervalEvent::span(0, 10)?]);
/// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(2, 5)?])
///     .with_observed(stopped_at_ten);
///
/// // Inactive and unknown both read as "not active", and only one is known.
/// assert!(!up.contains(7) && up.is_observed(7));
/// assert!(!up.contains(20) && !up.is_observed(20));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # Data stays inside the extent
///
/// A sequence never holds data outside its extent. `with_observed` sets the
/// extent and cuts the data to it, spans clipped and points dropped, while
/// inserting an event outside it **grows** the extent to the smallest span
/// holding both, because an event is evidence that its instant was observed:
/// the instants between the old extent and the event become known inactive.
/// A point at `t` adds `[t, t + 1)`, and a point at `i64::MAX` adds nothing; a
/// closed span adds itself. The open span of a timeline is no exception: a
/// start at `at` adds `[at, at + 1)`, and the open span is stored up to the
/// extent's end, unknown after it. Widening the extent's end extends the open
/// span to the new end, until an end closes it and grows the extent to the
/// closed span.
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::{Extent, TimePointSequence};
///
/// let mut readings = TimePointSequence::new("readings");
/// assert_eq!(readings.observed(), &Extent::nothing());
///
/// readings.insert(TimePointEvent::new(2, 1.5));
/// readings.insert(TimePointEvent::new(7, 1.8));
/// assert_eq!(readings.observed().as_slice()[0].bounds(), (2, 8));
///
/// // Between the two points: no event, and known so.
/// assert!(readings.get(5).is_empty() && readings.is_observed(5));
/// assert!(!readings.is_observed(9));
/// ```
///
/// # Operations
///
/// For operands `a` and `b` observed over `Ea` and `Eb`, each result is
/// observed over one span, and its spans are cut to it:
///
/// | Operation | Observed over |
/// |---|---|
/// | `a ∪ b`, `a ∩ b`, `a \ b`, `a △ b` | `Ea ∩ Eb` |
/// | `a.complement()` | `Ea`, and it is active on `Ea \ a` |
/// | `a.transform(alpha, beta)` | the instants whose whole window lies in `Ea` |
///
/// Extents that do not overlap give a result observed over no instant. A
/// transform reads, at `t`, the window from `t - max(alpha, beta)` to
/// `t - min(alpha, beta)`, so it is observed over
/// `[s + max(alpha, beta), e + min(alpha, beta))` for `Ea = [s, e)`, or no
/// instant when that is empty. Bounds at `i64::MIN` and `i64::MAX` stay where
/// they are when an extent is shifted, so an extent of everything stays
/// everything.
///
/// [`TimeIntervalSequence`]: crate::sequences::TimeIntervalSequence
/// [`TimePointSequence`]: crate::sequences::TimePointSequence
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extent {
    /// The one span observed, `None` when no instant is.
    span: Option<TimeIntervalEvent<()>>,
}

impl Extent {
    /// Every instant, as `[i64::MIN, i64::MAX)`: observed always, nothing
    /// is unknown.
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            span: Some(TimeIntervalEvent::raw(Timestamp::MIN, Timestamp::MAX)),
        }
    }

    /// No instant at all: everything is unknown.
    #[must_use]
    pub const fn nothing() -> Self {
        Self { span: None }
    }

    /// The smallest span holding every span of `spans`, given in any order:
    /// the instants between them are observed too. No span gives
    /// [`Extent::nothing`].
    #[must_use]
    pub fn from_spans(spans: Vec<TimeIntervalEvent<()>>) -> Self {
        let mut extent = Self::nothing();
        extent.grow(&spans);
        extent
    }

    /// Whether `timestamp` is observed.
    #[must_use]
    pub fn contains(&self, timestamp: Timestamp) -> bool {
        self.span
            .is_some_and(|span| span.start() <= timestamp && timestamp < span.end())
    }

    /// The span of the extent, as a slice of one span, or of none when no
    /// instant is observed.
    #[must_use]
    pub fn as_slice(&self) -> &[TimeIntervalEvent<()>] {
        self.span.as_slice()
    }

    /// The span of the extent, `None` when no instant is observed.
    pub(crate) const fn span(&self) -> Option<TimeIntervalEvent<()>> {
        self.span
    }

    /// The instants of `range`, as an extent.
    ///
    /// Unbounded sides reach [`Timestamp::MIN`] and [`Timestamp::MAX`], as in
    /// [`Extent::everything`]. The instant `i64::MAX` is outside every extent,
    /// so `..=i64::MAX` covers what `..` does. A range with no instant in it,
    /// reversed ones included, gives [`Extent::nothing`].
    pub(crate) fn of_range(range: &impl RangeBounds<Timestamp>) -> Self {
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

    /// The instants of `[start, end)`, or no instant when `start >= end`.
    pub(crate) const fn between(start: Timestamp, end: Timestamp) -> Self {
        Self {
            span: if start < end {
                Some(TimeIntervalEvent::raw(start, end))
            } else {
                None
            },
        }
    }

    /// The instants observed by both extents.
    #[must_use]
    pub(crate) fn intersection(&self, other: &Self) -> Self {
        Self {
            span: self
                .span
                .zip(other.span)
                .and_then(|(mine, theirs)| mine.intersection(&theirs)),
        }
    }

    /// Narrow to the instants `other` also observes.
    pub(crate) fn narrow(&mut self, other: &Self) {
        *self = self.intersection(other);
    }

    /// Whether the span `[start, end)` lies inside the extent.
    pub(crate) fn covers(&self, start: Timestamp, end: Timestamp) -> bool {
        self.span
            .is_some_and(|span| span.start() <= start && end <= span.end())
    }

    /// Grow the extent to the smallest span holding it and every span of
    /// `spans`.
    pub(crate) fn grow(&mut self, spans: &[TimeIntervalEvent<()>]) {
        for span in spans {
            let (start, end) = match self.span {
                Some(observed) => (
                    observed.start().min(span.start()),
                    observed.end().max(span.end()),
                ),
                None => span.bounds(),
            };
            *self = Self::between(start, end);
        }
    }

    /// The extent `[s, e)` moved to `[s + lower, e + upper)`, or no instant
    /// when nothing is left of it.
    ///
    /// Bounds at the limits of the timestamp range stand for "without end",
    /// so they stay put, and any other bound saturates rather than overflows.
    #[must_use]
    pub(crate) fn shifted(&self, lower: Timestamp, upper: Timestamp) -> Self {
        self.span.map_or_else(Self::nothing, |span| {
            Self::between(
                shift_bound(span.start(), lower),
                shift_bound(span.end(), upper),
            )
        })
    }
}

impl Default for Extent {
    /// No instant, as [`Extent::nothing`]: a new sequence is unobserved.
    fn default() -> Self {
        Self::nothing()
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
