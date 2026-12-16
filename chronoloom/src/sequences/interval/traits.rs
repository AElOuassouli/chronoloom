//! The standard-library traits an interval sequence implements.

use core::fmt;
use std::ops::Index;
use std::{slice, vec};

use crate::primitives::TimeIntervalEvent;
use crate::sequences::observation_time::ObservationTime;

use super::TimeIntervalSequence;
use crate::primitives::interval::spans::normalize;

impl fmt::Display for TimeIntervalSequence {
    /// How the interval sequence describes itself: its label.
    ///
    /// The spans are not written — this says *what* the interval sequence is, not what
    /// is in it. Use [`Debug`] for that.
    ///
    /// [`Debug`]: core::fmt::Debug
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

impl PartialEq for TimeIntervalSequence {
    /// Two interval sequences are equal when they have the same label and unit, cover
    /// the same instants over the same observation time, and are both closed or both
    /// open, from the same start, since the same instant and with the same
    /// spans recorded across it.
    ///
    /// The label counts because it is part of what an interval sequence *is*: `up`
    /// and `reachable` are two states, even on a day they happened to coincide.
    /// [`covers_same`] is the other half on its own, and the one the set-algebra
    /// identities are stated with.
    ///
    /// Written out rather than derived so the spans, the label, the unit, the
    /// observation time and the open span alone decide. The duration is a function of the spans —
    /// comparing it could only ever agree, or reveal a bookkeeping bug by
    /// disagreeing, and equality is the wrong place to discover that.
    ///
    /// [`covers_same`]: TimeIntervalSequence::covers_same
    fn eq(&self, other: &Self) -> bool {
        self.spans == other.spans
            && self.label == other.label
            && self.unit == other.unit
            && self.observation_time == other.observation_time
            && self.open == other.open
    }
}

impl Eq for TimeIntervalSequence {}

impl Extend<TimeIntervalEvent<()>> for TimeIntervalSequence {
    /// Mark every span as covered, merging into what is already there, as
    /// inserting them one by one with [`insert`] does.
    ///
    /// Extending cannot fail, so the spans [`insert`] would refuse are
    /// skipped: on an interval sequence ending with an open span, those ending after
    /// the instant it was (re-)opened. They change nothing, the observation time
    /// included, as though they had not been fed.
    ///
    /// [`insert`]: TimeIntervalSequence::insert
    fn extend<I: IntoIterator<Item = TimeIntervalEvent<()>>>(&mut self, spans: I) {
        // Appending and renormalizing beats inserting one at a time: it shifts
        // the tail once rather than once per span.
        let mut combined = std::mem::take(&mut self.spans);
        match self.open {
            // The one comparison `insert` refuses by, the two errors together.
            Some(open) => {
                combined.extend(spans.into_iter().filter(|span| span.end() <= open.since))
            }
            None => combined.extend(spans),
        }

        // Marking more of a state covered does not change which state it is, so
        // the description carries over untouched.
        let spans = normalize(combined);
        let observation_time = ObservationTime::hull(self.observation_time, &spans);
        let (open, unit) = (self.open, self.unit);
        *self = Self::from_parts(self.label.clone(), spans, observation_time);
        self.open = open;
        self.unit = unit;
        self.settle_open_span();
    }
}

impl Index<usize> for TimeIntervalSequence {
    type Output = TimeIntervalEvent<()>;

    /// The span at position `index`, counting from the earliest.
    ///
    /// # Panics
    ///
    /// If `index` is past the end. Use [`nth`] to get an `Option` instead.
    ///
    /// [`nth`]: TimeIntervalSequence::nth
    fn index(&self, index: usize) -> &Self::Output {
        &self.spans[index]
    }
}

impl<'a> IntoIterator for &'a TimeIntervalSequence {
    type Item = &'a TimeIntervalEvent<()>;
    type IntoIter = slice::Iter<'a, TimeIntervalEvent<()>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for TimeIntervalSequence {
    type Item = TimeIntervalEvent<()>;
    type IntoIter = vec::IntoIter<TimeIntervalEvent<()>>;

    /// Consume the sequence, yielding owned spans earliest first.
    fn into_iter(self) -> Self::IntoIter {
        self.spans.into_iter()
    }
}
