//! The interval event primitive: a value attached to a span of time.

use crate::primitives::Timestamp;

mod errors;
mod operations;

pub use self::errors::IntervalError;

/// A value attached to a half-open span of time `[start, end)`.
///
/// `start` is included and `end` is excluded, so two intervals that merely
/// touch — `[0, 5)` and `[5, 9)` — share no instant. The span is always
/// non-empty: [`new`] rejects anything where `end` is not strictly after
/// `start`.
///
/// # Open spans
///
/// A span is a start and an *optional* end: an ongoing span, made with
/// [`open`] or [`open_span`], has no end yet, and [`end`] returns `None`.
/// An open span covers every instant from its start on, so it is stored with
/// the end [`Timestamp::MAX`], which already meant "until the end of time":
/// `new(start, i64::MAX, value)` is an open span too. [`end_or_max`] reads
/// that stored bound, which is what the interval algebra computes with, and so
/// do [`bounds`] and [`into_parts`]. [`duration`] of an open span saturates
/// like any other.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
///
/// let ongoing = TimeIntervalEvent::open(60, "cool-down")?;
///
/// assert!(ongoing.is_open());
/// assert_eq!(ongoing.end(), None);
/// assert_eq!(ongoing.end_or_max(), i64::MAX);
/// assert_eq!(TimeIntervalEvent::new(60, i64::MAX, "cool-down")?, ongoing);
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// The payload is generic and unconstrained, so an interval can carry a label,
/// a measurement, a collection, or nothing at all — see [`span`] for the
/// valueless case.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
///
/// let phase = TimeIntervalEvent::new(0, 60, "warm-up")?;
///
/// assert_eq!(phase.start(), 0);
/// assert_eq!(phase.end(), Some(60));
/// assert_eq!(phase.value(), &"warm-up");
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// Ordering is deliberately not derived: comparing intervals would otherwise
/// fold the payload into the comparison, and there is more than one defensible
/// order over spans. Sort on an explicit key instead.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
///
/// let mut phases = vec![
///     TimeIntervalEvent::new(10, 20, 'b')?,
///     TimeIntervalEvent::new(0, 10, 'a')?,
/// ];
/// phases.sort_by_key(TimeIntervalEvent::start);
///
/// assert_eq!(*phases[0].value(), 'a');
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # Layout
///
/// The layout is `#[repr(C)]` and part of the public API: `start`, then `end`,
/// then the value, with C's alignment and padding. A valueless span is
/// therefore exactly two timestamps, and a slice of spans can be read in place
/// as an `n × 2` array of them by code that is not Rust. An open span is no
/// different there: its `end` field holds [`Timestamp::MAX`].
///
/// [`bounds`]: TimeIntervalEvent::bounds
/// [`duration`]: TimeIntervalEvent::duration
/// [`end`]: TimeIntervalEvent::end
/// [`end_or_max`]: TimeIntervalEvent::end_or_max
/// [`into_parts`]: TimeIntervalEvent::into_parts
/// [`new`]: TimeIntervalEvent::new
/// [`open`]: TimeIntervalEvent::open
/// [`open_span`]: TimeIntervalEvent::open_span
/// [`span`]: TimeIntervalEvent::span
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct TimeIntervalEvent<T> {
    start: Timestamp,
    end: Timestamp,
    value: T,
}

impl<T> TimeIntervalEvent<T> {
    /// Attach `value` to the half-open span `[start, end)`.
    ///
    /// # Errors
    ///
    /// Returns [`IntervalError::EndNotAfterStart`] unless `start < end`. Both
    /// inverted spans and empty ones are rejected, so every
    /// `TimeIntervalEvent` covers at least one instant.
    ///
    /// ```
    /// use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
    ///
    /// assert!(TimeIntervalEvent::new(0, 5, ()).is_ok());
    ///
    /// assert_eq!(
    ///     TimeIntervalEvent::new(5, 5, ()),
    ///     Err(IntervalError::EndNotAfterStart { start: 5, end: 5 }),
    /// );
    /// assert_eq!(
    ///     TimeIntervalEvent::new(9, 0, ()),
    ///     Err(IntervalError::EndNotAfterStart { start: 9, end: 0 }),
    /// );
    /// ```
    pub fn new(start: Timestamp, end: Timestamp, value: T) -> Result<Self, IntervalError> {
        if start < end {
            Ok(Self { start, end, value })
        } else {
            Err(IntervalError::EndNotAfterStart { start, end })
        }
    }

    /// Attach `value` to the open span starting at `start`, which has no end
    /// yet.
    ///
    /// # Errors
    ///
    /// Returns [`IntervalError::EndNotAfterStart`] when `start` is
    /// [`Timestamp::MAX`], the one instant an open span cannot start at.
    pub fn open(start: Timestamp, value: T) -> Result<Self, IntervalError> {
        Self::new(start, Timestamp::MAX, value)
    }

    /// The first instant covered by the span.
    #[must_use]
    pub const fn start(&self) -> Timestamp {
        self.start
    }

    /// The first instant *past* the span, which the span does not cover, or
    /// `None` while the span is open.
    #[must_use]
    pub const fn end(&self) -> Option<Timestamp> {
        if self.is_open() {
            None
        } else {
            Some(self.end)
        }
    }

    /// Whether the span has no end yet: it covers every instant from its start
    /// on.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.end == Timestamp::MAX
    }

    /// The stored end bound: the end of a closed span, [`Timestamp::MAX`] for
    /// an open one.
    #[must_use]
    pub const fn end_or_max(&self) -> Timestamp {
        self.end
    }

    /// The span as a `(start, end)` pair, the end of an open span being
    /// [`Timestamp::MAX`].
    #[must_use]
    pub const fn bounds(&self) -> (Timestamp, Timestamp) {
        (self.start, self.end)
    }

    /// How long the span lasts, in the same ticks as its bounds.
    ///
    /// Always strictly positive, since an interval cannot be empty. The
    /// subtraction saturates, so a span covering nearly the whole `i64` range
    /// reports [`i64::MAX`] rather than overflowing. An open span is measured
    /// up to [`Timestamp::MAX`], with the same saturation.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    ///
    /// assert_eq!(TimeIntervalEvent::new(3, 9, ())?.duration(), 6);
    /// assert_eq!(
    ///     TimeIntervalEvent::new(i64::MIN, i64::MAX, ())?.duration(),
    ///     i64::MAX,
    /// );
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub const fn duration(&self) -> i64 {
        self.end.saturating_sub(self.start)
    }

    /// The value carried by this interval.
    #[must_use]
    pub const fn value(&self) -> &T {
        &self.value
    }

    /// Consume the interval and return its value, dropping the bounds.
    #[must_use]
    pub fn into_value(self) -> T {
        self.value
    }

    /// Consume the interval and return its bounds and value, the end of an
    /// open span being [`Timestamp::MAX`].
    #[must_use]
    pub fn into_parts(self) -> (Timestamp, Timestamp, T) {
        (self.start, self.end, self.value)
    }

    /// Transform the payload, keeping the same span.
    ///
    /// Cannot fail: the bounds are already valid and are left untouched.
    #[must_use]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> TimeIntervalEvent<U> {
        TimeIntervalEvent {
            start: self.start,
            end: self.end,
            value: f(self.value),
        }
    }
}

impl TimeIntervalEvent<()> {
    /// Build a bare span `[start, end)` that carries no value.
    ///
    /// A shorthand for `TimeIntervalEvent::new(start, end, ())`.
    ///
    /// # Errors
    ///
    /// Returns [`IntervalError::EndNotAfterStart`] unless `start < end`, just
    /// like [`new`].
    ///
    /// [`new`]: TimeIntervalEvent::new
    pub fn span(start: Timestamp, end: Timestamp) -> Result<Self, IntervalError> {
        Self::new(start, end, ())
    }

    /// Build a bare open span starting at `start`, which carries no value.
    ///
    /// A shorthand for `TimeIntervalEvent::open(start, ())`.
    ///
    /// # Errors
    ///
    /// Returns [`IntervalError::EndNotAfterStart`] when `start` is
    /// [`Timestamp::MAX`], just like [`open`].
    ///
    /// [`open`]: TimeIntervalEvent::open
    pub fn open_span(start: Timestamp) -> Result<Self, IntervalError> {
        Self::open(start, ())
    }

    /// Build a span whose bounds are already known to be valid.
    ///
    /// Crate-internal and unvalidated: the caller must have proven
    /// `start < end`, otherwise the non-empty invariant is broken. Every use
    /// derives its bounds from intervals that already uphold it — the interval
    /// operations here, and the merging in [`sequences`]. Validating again
    /// would be dead code, and an `expect` would add a panic path that can
    /// never fire.
    ///
    /// [`sequences`]: crate::sequences
    pub(crate) const fn raw(start: Timestamp, end: Timestamp) -> Self {
        Self {
            start,
            end,
            value: (),
        }
    }
}
