//! When the result of a set operation is open: what each operand says of the
//! instants after everything observed, combined as "ongoing until changed".

use crate::primitives::{TimeIntervalEvent, Timestamp};

use super::normalization::absorb;
use super::operations::intersection_spans;
use super::{OpenSpan, TimeIntervalSequence};

/// What a timeline says of the instants after every observed one, and from
/// which instant on it says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tail {
    /// Open since the instant: active until an end not known yet.
    Open(Timestamp),
    /// Closed, and known active from the instant to the end of time.
    Active(Timestamp),
    /// Closed, and known inactive from the instant to the end of time.
    Inactive(Timestamp),
    /// Closed, and not observed up to the end of time.
    Unknown,
}

impl TimeIntervalSequence {
    /// What this timeline says of the instants after every observed one.
    pub(super) fn tail(&self) -> Tail {
        if let Some(open) = self.open {
            return Tail::Open(open.since);
        }
        let Some(observed) = self
            .observation_time
            .filter(|observed| observed.end() == Timestamp::MAX)
        else {
            return Tail::Unknown;
        };
        match self.spans.last() {
            Some(last) if last.end() == Timestamp::MAX => Tail::Active(last.start()),
            last => Tail::Inactive(
                last.map_or(observed.start(), |last| last.end().max(observed.start())),
            ),
        }
    }

    /// The spans this timeline holds whatever an open span's end: the closed
    /// spans before the instant it was opened, and what was recorded across
    /// that instant after it.
    pub(super) fn recorded(&self) -> Vec<TimeIntervalEvent<()>> {
        let Some(open) = self.open else {
            return self.spans.clone();
        };
        let mut recorded = intersection_spans(
            &self.spans,
            &[TimeIntervalEvent::raw(Timestamp::MIN, open.since)],
        );
        if open.recorded_until > open.since {
            absorb(
                &mut recorded,
                TimeIntervalEvent::raw(open.since, open.recorded_until),
            );
        }
        recorded
    }

    /// The result of an operation, open since `since` when there is one, with
    /// `recorded` the spans the operation gives over what its operands record.
    ///
    /// What those spans cover from `since` on is what closing the result must
    /// keep, as an open span keeps what was recorded across the instant it was
    /// opened. That is one block from `since` at most: anything else, a span
    /// apart from it, would be lost by an end, so the result is closed then.
    /// The open instant is moved to the start of the observation time when it
    /// is earlier, and the result is closed when the observation time ends at
    /// or before it, as [`fit_open_span`](Self::fit_open_span) does.
    pub(super) fn opened_since(
        mut self,
        since: Option<Timestamp>,
        recorded: impl FnOnce() -> Vec<TimeIntervalEvent<()>>,
    ) -> Self {
        // The open instant lies inside the observation time: moved to its
        // start when it is earlier, and the result is closed when nothing
        // observed is left from it on.
        let Some((since, observed)) = since.and_then(|since| {
            self.observation_time
                .filter(|observed| since < observed.end())
                .map(|observed| (since.max(observed.start()), observed))
        }) else {
            return self;
        };
        // What the operands record lies inside the result's observation time
        // only where both observed it.
        let after = intersection_spans(
            &recorded(),
            &[TimeIntervalEvent::raw(since, observed.end())],
        );
        let recorded_until = match after.as_slice() {
            [] => since,
            [block] if block.start() == since => block.end(),
            _ => return self,
        };
        self.open = Some(OpenSpan {
            start: since,
            since,
            recorded_until,
        });
        self.follow_open_start();
        self
    }

    /// This timeline, its last span open since `since`.
    ///
    /// Crate-private and unchecked: the caller must have made it active on
    /// every observed instant from `since` on, the invariant of an open span,
    /// with nothing recorded across `since`. Closed, as everywhere, when the
    /// observation time ends at or before `since`.
    pub(crate) fn opened_at(mut self, since: Timestamp) -> Self {
        self.open = Some(OpenSpan::at(since));
        self.fit_open_span();
        self
    }
}

/// The instant the union is open since: it is ongoing while an open operand
/// is, unless the other is known active for good anyway.
pub(super) fn union_since(first: Tail, second: Tail) -> Option<Timestamp> {
    match (first, second) {
        (Tail::Active(_), _) | (_, Tail::Active(_)) => None,
        (Tail::Open(first), Tail::Open(second)) => Some(first.min(second)),
        (Tail::Open(since), _) | (_, Tail::Open(since)) => Some(since),
        _ => None,
    }
}

/// The instant the intersection is open since: it is ongoing while both
/// operands are active and at least one of them is open.
pub(super) fn intersection_since(first: Tail, second: Tail) -> Option<Timestamp> {
    match (first, second) {
        (Tail::Open(first), Tail::Open(second) | Tail::Active(second))
        | (Tail::Active(first), Tail::Open(second)) => Some(first.max(second)),
        _ => None,
    }
}

/// The instant `first \ second` is open since: it is ongoing while `first`
/// is open and `second` is known inactive for good.
pub(super) fn difference_since(first: Tail, second: Tail) -> Option<Timestamp> {
    match (first, second) {
        (Tail::Open(first), Tail::Inactive(second)) => Some(first.max(second)),
        _ => None,
    }
}

/// The instant the symmetric difference is open since: it is ongoing while
/// one operand is open and the other known inactive for good.
pub(super) fn symmetric_difference_since(first: Tail, second: Tail) -> Option<Timestamp> {
    match (first, second) {
        (Tail::Open(open), Tail::Inactive(inactive))
        | (Tail::Inactive(inactive), Tail::Open(open)) => Some(open.max(inactive)),
        _ => None,
    }
}
