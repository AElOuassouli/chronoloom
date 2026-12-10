//! An always-ordered sequence of point events.

use crate::primitives::{TimePointEvent, Timestamp};
use crate::sequences::observation_time::ObservationTime;
use crate::sequences::Unit;

mod accessors;
mod mutation;
pub mod operators;
mod queries;
mod slice;
mod traits;

/// A collection of [`TimePointEvent`]s that is always in time order.
///
/// Events may arrive in any order and several may share an instant; the
/// sequence always reads oldest first, and within one instant in the order the
/// events were added.
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::TimePointSequence;
///
/// let mut readings = TimePointSequence::new("readings");
/// readings.insert(TimePointEvent::new(30, 'c'));
/// readings.insert(TimePointEvent::new(10, 'a'));
/// readings.insert(TimePointEvent::new(20, 'b'));
///
/// let order: Vec<char> = readings.iter().map(|e| *e.value()).collect();
/// assert_eq!(order, ['a', 'b', 'c']);
/// ```
///
/// # Cost
///
/// Events live in one contiguous `Vec`, kept sorted by timestamp. That layout
/// decides every cost here:
///
/// - Looking up an instant, a window, or a neighbour is logarithmic — a binary
///   search over the maintained order.
/// - Reading by position, or the sequence as a slice, is constant.
/// - [`insert`] is *amortized constant* when the event belongs at the end,
///   which is how events usually arrive. Inserting into the middle, or
///   [`remove`], costs a shift of everything after the touched instant. The
///   search stays logarithmic; the shift is a `memmove`, so it runs at memory
///   bandwidth rather than chasing pointers.
///
/// When the events already exist, build with [`from_events`] rather than a loop
/// of [`insert`]: it sorts once, in place, instead of finding a home for each
/// event in turn.
///
/// # What the sequence records
///
/// Every sequence has a [`label`]: a plain string naming the quantity it is a
/// record *of*, such as `temperature` or `log`, and the sequence's identity.
/// There is no sequence without one, which is why the constructors ask for the
/// label before they ask for events, and why there is no
/// [`collect`][Iterator::collect] into one. [`set_label`] replaces it.
///
/// Because the label is part of what a sequence *is*, it is part of equality
/// too: `temperature` and `humidity` are two records even when they happen to
/// hold the same events.
///
/// # What was observed
///
/// A sequence also knows the instants it was observed over, its
/// [`observation_time`], an [`ObservationTime`] or `None`, so that "no event"
/// can be told from "not observed" with [`is_observed`]. A new sequence is
/// observed over no instant, and its observation time grows from its events:
/// inserting an event outside it grows the observation time to the smallest
/// span holding both, so the instants between them read as known to hold no
/// event. [`with_observation_time`] sets it and drops the events outside it.
/// Equality includes the observation time.
///
/// # Unit
///
/// A sequence may say what [`Unit`] its values are in, with [`set_unit`]; a
/// new one has none. Every operation that derives a sequence from this one
/// keeps it, and equality includes it.
///
/// The functions of [`operators`] apply the operators an expression is built
/// from, reading the events only and ignoring the observation time.
///
/// [`label`]: TimePointSequence::label
/// [`set_label`]: TimePointSequence::set_label
/// [`set_unit`]: TimePointSequence::set_unit
/// [`is_observed`]: TimePointSequence::is_observed
/// [`observation_time`]: TimePointSequence::observation_time
/// [`with_observation_time`]: TimePointSequence::with_observation_time
/// [`from_events`]: TimePointSequence::from_events
/// [`insert`]: TimePointSequence::insert
/// [`remove`]: TimePointSequence::remove
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimePointSequence<T> {
    /// Sorted by timestamp, and stable within one instant: events sharing a
    /// timestamp stay in the order they were added. Every method here either
    /// preserves that or restores it before returning.
    events: Vec<TimePointEvent<T>>,
    /// The label: what the sequence is a record of, and its identity. Never
    /// absent, for the same reason a timeline always has one.
    label: String,
    /// The instants the sequence was observed over, `None` when no instant
    /// was. `events` always lies inside it, except an event stamped
    /// `i64::MAX`, which no observation time can cover.
    observation_time: Option<ObservationTime>,
    /// The unit the values are in, `None` when the sequence does not say.
    unit: Option<Unit>,
}

impl<T> TimePointSequence<T> {
    /// Create an empty record of the quantity `label`.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            events: Vec::new(),
            label: label.into(),
            observation_time: None,
            unit: None,
        }
    }

    /// Build a record of `label` from events already in hand.
    ///
    /// The usual way to create one when the data exists up front rather than
    /// arriving over time. The events may be in any order; they are sorted
    /// once, in place, reusing the `Vec` you pass rather than building a second
    /// one. Events sharing an instant keep the order they appear in. The
    /// sequence is observed from its first event to its last one.
    ///
    /// Already-ordered input costs only a scan to confirm it — the sort
    /// recognises a sorted run and does no work — so there is no reason to
    /// reach for anything else when the data comes out of a time-ordered file
    /// or query.
    ///
    /// ```
    /// use chronoloom::primitives::TimePointEvent;
    /// use chronoloom::sequences::TimePointSequence;
    ///
    /// let readings = TimePointSequence::from_events("readings", vec![
    ///     TimePointEvent::new(20, 2.0),
    ///     TimePointEvent::new(10, 1.0),
    /// ]);
    ///
    /// assert_eq!(readings.first().map(|e| e.timestamp()), Some(10));
    /// ```
    #[must_use]
    pub fn from_events(label: impl Into<String>, mut events: Vec<TimePointEvent<T>>) -> Self {
        // Stable, so events sharing an instant keep their given order.
        events.sort_by_key(TimePointEvent::timestamp);
        let mut sequence = Self {
            events,
            label: label.into(),
            observation_time: None,
            unit: None,
        };
        // Sorted, so the first event and the last one below `i64::MAX`, which
        // adds nothing, bound the observation time.
        let first = sequence.events.first().map(TimePointEvent::timestamp);
        let last = sequence
            .events
            .iter()
            .rev()
            .map(TimePointEvent::timestamp)
            .find(|&at| at < Timestamp::MAX);
        if let (Some(first), Some(last)) = (first, last) {
            sequence.observe_instant(first);
            sequence.observe_instant(last);
        }
        sequence
    }

    /// Wrap events already in time order, keeping `observation_time` as
    /// given.
    ///
    /// Unlike `with_observation_time` it does not clip, because the edges of a
    /// timeline sit on the exclusive end of its observation time. Loading a
    /// document is its only use.
    #[cfg(feature = "serde")]
    pub(crate) const fn from_parts(
        label: String,
        events: Vec<TimePointEvent<T>>,
        observation_time: Option<ObservationTime>,
    ) -> Self {
        Self {
            events,
            label,
            observation_time,
            unit: None,
        }
    }
}
