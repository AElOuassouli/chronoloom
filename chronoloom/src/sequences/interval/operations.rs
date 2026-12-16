//! The four set operations over interval sequences.
//!
//! All four share the same shape, so none of the methods below restates it:
//! both operands are borrowed and left untouched, the result is a new sequence,
//! and because both inputs are already ordered the work is a single pass over
//! the two — linear in their combined length, with no sorting. Each result
//! describes itself as the operation applied to what its operands describe, so
//! `up.union(&busy)` is `up ∪ busy`. The result keeps the operands' unit when
//! they have the same one, and has none otherwise. It is observed over the
//! instants both operands are observed over, and its spans are cut to them.

use crate::sequences::observation_time::ObservationTime;
use crate::sequences::Unit;

use super::labels;
use super::ongoing::{
    difference_since, intersection_since, symmetric_difference_since, union_since,
};
use super::TimeIntervalSequence;
use crate::primitives::interval::spans::{difference_spans, intersection_spans, union_spans};

impl TimeIntervalSequence {
    /// The instants covered by **either** interval sequence.
    ///
    /// Spans that touch across the two merge, as they would within one:
    /// `[0, 5)` here and `[5, 9)` there become `[0, 9)`.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::{ObservationTime, TimeIntervalSequence};
    ///
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 5)?])
    ///     .with_observation_time(ObservationTime::everything());
    /// let extra = TimeIntervalSequence::from_spans("extra", vec![
    ///     TimeIntervalEvent::span(5, 9)?,
    ///     TimeIntervalEvent::span(20, 30)?,
    /// ])
    /// .with_observation_time(ObservationTime::everything());
    ///
    /// let either = up.union(&extra);
    /// let bounds: Vec<(i64, i64)> = either.iter().map(TimeIntervalEvent::bounds).collect();
    /// assert_eq!(bounds, [(0, 9), (20, 30)]);
    /// assert_eq!(either.to_string(), "up ∪ extra");
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        let observation_time =
            ObservationTime::shared(self.observation_time, other.observation_time);
        let spans = intersection_spans(
            &union_spans(&self.spans, &other.spans),
            observation_time.map(ObservationTime::span).as_slice(),
        );

        Self {
            unit: self.shared_unit(other),
            ..Self::from_parts(
                labels::combined(&self.label, "∪", &other.label),
                spans,
                observation_time,
            )
        }
        .opened_since(union_since(self.tail(), other.tail()), || {
            union_spans(&self.recorded(), &other.recorded())
        })
    }

    /// The instants covered by **both** interval sequences.
    ///
    /// Because spans are half-open, interval sequences that merely touch share no
    /// instant and so intersect to nothing.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 100)?]);
    /// let busy = TimeIntervalSequence::from_spans("busy", vec![
    ///     TimeIntervalEvent::span(10, 20)?,
    ///     TimeIntervalEvent::span(30, 40)?,
    /// ]);
    ///
    /// // Everything busy happened while up, so the overlap covers `busy` exactly
    /// // — under a description of its own.
    /// let overlap = up.intersection(&busy);
    /// assert!(overlap.covers_same(&busy));
    /// assert_eq!(overlap.to_string(), "up ∩ busy");
    ///
    /// let touching = TimeIntervalSequence::from_spans("touching", vec![
    ///     TimeIntervalEvent::span(100, 200)?,
    /// ]);
    /// assert!(up.intersection(&touching).is_empty());
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        // Each side's spans lie inside its own observation time, so what they
        // share lies inside both.
        let spans = intersection_spans(&self.spans, &other.spans);

        Self {
            unit: self.shared_unit(other),
            ..Self::from_parts(
                labels::combined(&self.label, "∩", &other.label),
                spans,
                ObservationTime::shared(self.observation_time, other.observation_time),
            )
        }
        .opened_since(intersection_since(self.tail(), other.tail()), || {
            intersection_spans(&self.recorded(), &other.recorded())
        })
    }

    /// The instants covered by this interval sequence but **not** by `other`.
    ///
    /// A span of `other` landing inside one of ours splits it in two.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::{ObservationTime, TimeIntervalSequence};
    ///
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 100)?])
    ///     .with_observation_time(ObservationTime::everything());
    /// let maintenance = TimeIntervalSequence::from_spans("maintenance", vec![
    ///     TimeIntervalEvent::span(10, 20)?,
    ///     TimeIntervalEvent::span(30, 40)?,
    /// ])
    /// .with_observation_time(ObservationTime::everything());
    ///
    /// let serving = up.difference(&maintenance);
    /// let bounds: Vec<(i64, i64)> = serving.iter().map(TimeIntervalEvent::bounds).collect();
    /// assert_eq!(bounds, [(0, 10), (20, 30), (40, 100)]);
    /// assert_eq!(serving.to_string(), "up \\ maintenance");
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn difference(&self, other: &Self) -> Self {
        let label = labels::combined(&self.label, "\\", &other.label);

        let observation_time =
            ObservationTime::shared(self.observation_time, other.observation_time);
        // Only what is known stays: an instant active here is unknown, not
        // active, where `other` was not observed.
        let spans = intersection_spans(
            &difference_spans(&self.spans, &other.spans),
            observation_time.map(ObservationTime::span).as_slice(),
        );

        Self {
            unit: self.shared_unit(other),
            ..Self::from_parts(label, spans, observation_time)
        }
        .opened_since(difference_since(self.tail(), other.tail()), || {
            difference_spans(&self.recorded(), &other.recorded())
        })
    }

    /// The instants covered by exactly **one** of the two interval sequences.
    ///
    /// The set-algebra exclusive-or: an instant belongs to the result when it
    /// is in this interval sequence or the other, but not both.
    ///
    /// Composed as `(self - other) ∪ (other - self)`, so still linear. That is
    /// how the spans are found, but not how the result describes itself: it is
    /// `self △ other`, the operation asked for, rather than the route taken to
    /// it.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::{ObservationTime, TimeIntervalSequence};
    ///
    /// let a = TimeIntervalSequence::from_spans("a", vec![TimeIntervalEvent::span(0, 10)?])
    ///     .with_observation_time(ObservationTime::everything());
    /// let b = TimeIntervalSequence::from_spans("b", vec![TimeIntervalEvent::span(5, 15)?])
    ///     .with_observation_time(ObservationTime::everything());
    ///
    /// let only_one = a.symmetric_difference(&b);
    /// let bounds: Vec<(i64, i64)> = only_one.iter().map(TimeIntervalEvent::bounds).collect();
    /// assert_eq!(bounds, [(0, 5), (10, 15)]);
    ///
    /// // Exactly the instants where the two disagree.
    /// assert!(only_one.contains(2));
    /// assert!(!only_one.contains(7));
    /// assert_eq!(only_one.to_string(), "a △ b");
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn symmetric_difference(&self, other: &Self) -> Self {
        let observation_time =
            ObservationTime::shared(self.observation_time, other.observation_time);
        let only_one = union_spans(
            &difference_spans(&self.spans, &other.spans),
            &difference_spans(&other.spans, &self.spans),
        );
        let spans = intersection_spans(
            &only_one,
            observation_time.map(ObservationTime::span).as_slice(),
        );

        Self {
            unit: self.shared_unit(other),
            ..Self::from_parts(
                labels::combined(&self.label, "△", &other.label),
                spans,
                observation_time,
            )
        }
        .opened_since(
            symmetric_difference_since(self.tail(), other.tail()),
            || {
                let (mine, theirs) = (self.recorded(), other.recorded());
                union_spans(
                    &difference_spans(&mine, &theirs),
                    &difference_spans(&theirs, &mine),
                )
            },
        )
    }

    /// The unit of a set operation's result: the operands' when they have the
    /// same one, none otherwise.
    fn shared_unit(&self, other: &Self) -> Option<Unit> {
        if self.unit == other.unit {
            self.unit
        } else {
            None
        }
    }
}
