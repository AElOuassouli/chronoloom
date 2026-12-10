//! Reading a timeline: its label, how much it covers, and what sits at
//! a given instant.

use std::slice;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::sequences::observation_time::ObservationTime;
use crate::sequences::Unit;

use super::labels;
use crate::primitives::interval::spans::{difference_spans, intersection_spans};

use super::TimeIntervalSequence;

impl TimeIntervalSequence {
    /// The label: what this timeline is the timeline of, and its identity.
    ///
    /// See [the type documentation][what] for the label a derived timeline is
    /// given.
    ///
    /// [what]: TimeIntervalSequence#what-the-timeline-describes
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Replace the label, keeping the data.
    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }

    /// The unit the timeline names, `None` when it does not say. A timeline
    /// holds no values: its unit is a statement the caller attaches, which the
    /// crate keeps, compares and carries through the set operations without
    /// interpreting it. It is never the unit of the instants.
    #[must_use]
    pub const fn unit(&self) -> Option<Unit> {
        self.unit
    }

    /// Replace the unit, keeping the data. Nothing is converted.
    pub const fn set_unit(&mut self, unit: Option<Unit>) {
        self.unit = unit;
    }

    /// Whether two timelines cover exactly the same instants, whatever they
    /// describe.
    ///
    /// Equality asks more than this — it asks that the two describe the same
    /// thing as well — so this is what the set-algebra identities are stated
    /// with: `A ∪ B` and `B ∪ A` cover the same instants under different
    /// descriptions.
    #[must_use]
    pub fn covers_same(&self, other: &Self) -> bool {
        self.spans == other.spans
    }

    /// Consume the sequence and return its spans, earliest first.
    ///
    /// The inverse of [`from_spans`], and free: the sequence hands over the
    /// `Vec` it was already holding. These are the normalized spans, not
    /// whatever was originally inserted.
    ///
    /// [`from_spans`]: TimeIntervalSequence::from_spans
    #[must_use]
    pub fn into_spans(self) -> Vec<TimeIntervalEvent<()>> {
        self.spans
    }

    /// How many spans the sequence holds, counting those that remain **after**
    /// merging.
    // Not a `const fn`: `Vec::len` is const-stable only from 1.87, past this
    // crate's 1.83 minimum supported Rust version.
    #[must_use]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    /// How much time the sequence covers in total, in the same ticks as its
    /// bounds.
    ///
    /// A constant-time read of a maintained total, not a walk. It counts
    /// *covered instants*, not inserted spans — see [the type
    /// documentation][duration] for why that distinction matters. Unsigned
    /// because a total is a magnitude, and wide enough for every sequence
    /// that can be built: disjoint spans inside `i64` cannot total more than
    /// `i64::MAX - i64::MIN`, which is exactly [`u64::MAX`]. An open span
    /// counts up to the end of the observation time, where what is known of it
    /// stops.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let mut uptime = TimeIntervalSequence::new("uptime");
    /// uptime.insert(TimeIntervalEvent::span(0, 10)?)?;
    /// assert_eq!(uptime.active_duration(), 10);
    ///
    /// // Overlapping: only the five new ticks count.
    /// uptime.insert(TimeIntervalEvent::span(5, 15)?)?;
    /// assert_eq!(uptime.active_duration(), 15);
    ///
    /// // Already covered: nothing to add.
    /// uptime.insert(TimeIntervalEvent::span(2, 8)?)?;
    /// assert_eq!(uptime.active_duration(), 15);
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    ///
    /// [duration]: TimeIntervalSequence#active-duration
    #[must_use]
    pub const fn active_duration(&self) -> u64 {
        self.active_duration
    }

    /// Whether the sequence covers no instants at all.
    // Not a `const fn`, for the same reason as `len`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The whole sequence as a slice, earliest span first. Constant time — the
    /// spans already sit contiguously.
    #[must_use]
    pub fn as_slice(&self) -> &[TimeIntervalEvent<()>] {
        &self.spans
    }

    /// The span at position `index`, counting from the earliest.
    #[must_use]
    pub fn nth(&self, index: usize) -> Option<&TimeIntervalEvent<()>> {
        self.spans.get(index)
    }

    /// Walk every span, earliest first.
    pub fn iter(&self) -> slice::Iter<'_, TimeIntervalEvent<()>> {
        self.spans.iter()
    }

    /// The earliest span, or `None` when the sequence covers nothing.
    #[must_use]
    pub fn first(&self) -> Option<&TimeIntervalEvent<()>> {
        self.spans.first()
    }

    /// The latest span, or `None` when the sequence covers nothing.
    #[must_use]
    pub fn last(&self) -> Option<&TimeIntervalEvent<()>> {
        self.spans.last()
    }

    /// The span covering `timestamp`, or `None` when the state was inactive.
    ///
    /// At most one span can cover an instant, because the sequence is disjoint.
    /// Spans are half-open, so a span's `start` is covered and its `end` is
    /// not. Logarithmic.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let uptime = TimeIntervalSequence::from_spans("uptime", vec![
    ///     TimeIntervalEvent::span(10, 20)?,
    /// ]);
    ///
    /// assert_eq!(uptime.at(15).map(TimeIntervalEvent::bounds), Some((10, 20)));
    /// assert_eq!(uptime.at(10).map(TimeIntervalEvent::bounds), Some((10, 20)));
    /// assert_eq!(uptime.at(20), None);
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub fn at(&self, timestamp: Timestamp) -> Option<&TimeIntervalEvent<()>> {
        // The only candidate is the last span starting at or before the
        // instant; anything earlier ended before it, anything later starts
        // after it.
        let candidate = self
            .spans
            .partition_point(|span| span.start() <= timestamp)
            .checked_sub(1)?;

        self.spans
            .get(candidate)
            .filter(|span| span.end() > timestamp)
    }

    /// Whether the state was active at `timestamp`.
    ///
    /// Half-open, as everywhere: a span covers its `start` but not its `end`.
    /// [`at`] returns the span itself and shows that edge.
    ///
    /// [`at`]: TimeIntervalSequence::at
    #[must_use]
    pub fn contains(&self, timestamp: Timestamp) -> bool {
        self.at(timestamp).is_some()
    }

    /// The start of the open last span, `None` when every span is closed.
    ///
    /// A span merged into the open one from before moves this start back to
    /// its own, and so does a start re-opening the last span. An end is still
    /// refused at or before the instant the span was (re-)opened: see
    /// [`end_at`].
    ///
    /// [`end_at`]: TimeIntervalSequence::end_at
    #[must_use]
    pub const fn open_start(&self) -> Option<Timestamp> {
        match self.open {
            Some(open) => Some(open.start),
            None => None,
        }
    }

    /// The instant the open span was (re-)opened, and the end of what was
    /// recorded across that instant after it, `None` when every span
    /// is closed.
    pub(crate) fn open_since(&self) -> Option<(Timestamp, Timestamp)> {
        self.open.map(|open| (open.since, open.recorded_until))
    }

    /// The spans of the timeline as events would rebuild it: the closed ones
    /// with their ends, then the open span, if any, from the instant it was
    /// (re-)opened with the end `None` in place of its stored parts, which
    /// the observation time rebuilds.
    ///
    /// The closed spans are cut at that instant, and what was recorded across
    /// it is a closed span starting there, which reads back as recorded.
    #[expect(
        dead_code,
        reason = "the cut of an open timeline, kept for turning a timeline into events"
    )]
    pub(crate) fn written_spans(&self) -> Vec<(Timestamp, Option<Timestamp>)> {
        let open = self.open_since();
        let mut spans: Vec<(Timestamp, Option<Timestamp>)> = self
            .iter()
            .take_while(|span| open.is_none_or(|(since, _)| span.start() < since))
            .map(|span| {
                let end = open.map_or(span.end(), |(since, _)| span.end().min(since));
                (span.start(), Some(end))
            })
            .collect();
        if let Some((since, recorded_until)) = open {
            if recorded_until > since {
                spans.push((since, Some(recorded_until)));
            }
            spans.push((since, None));
        }
        spans
    }

    /// Whether the last span is open: started and not ended yet.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The instants this timeline was observed over, `None` when it was
    /// observed over no instant.
    #[must_use]
    pub const fn observation_time(&self) -> Option<ObservationTime> {
        self.observation_time
    }

    /// Whether `timestamp` was observed, so that not being active there means
    /// inactive rather than unknown.
    #[must_use]
    pub fn is_observed(&self, timestamp: Timestamp) -> bool {
        self.observation_time
            .is_some_and(|observation_time| observation_time.contains(timestamp))
    }

    /// This timeline observed over `observation_time` instead: the observation
    /// time is set and the spans are cut to it. An open span stays open, and
    /// covers `observation_time` from the instant it was opened on, or from
    /// its start when that is later, up to the end of time over
    /// [`ObservationTime::everything`]; it is closed when `observation_time`
    /// ends at or before that instant.
    #[must_use]
    pub fn with_observation_time(mut self, observation_time: ObservationTime) -> Self {
        self.observation_time = Some(observation_time);
        self.clip();
        self.settle_open_span();
        self
    }

    /// Widen the observation time to `observation_time`, which covers it, as
    /// [`with_observation_time`](Self::with_observation_time) sets it: an open
    /// span is extended to the new end.
    pub(crate) fn widen_observation_time(&mut self, observation_time: ObservationTime) {
        self.observation_time = Some(observation_time);
        self.clip();
        self.settle_open_span();
    }

    /// Narrow the observation time to its overlap with `observation_time`,
    /// cutting the spans to it. An open span stays open while the observation
    /// time holds an instant from the one it was opened on, opened at its
    /// start when that is later, and is closed otherwise.
    pub fn observe(&mut self, observation_time: &ObservationTime) {
        self.observation_time =
            ObservationTime::shared(self.observation_time, Some(*observation_time));
        self.clip();
    }

    /// The instants observed and not active, as a timeline of the opposite
    /// state `¬A`, observed over the same observation time. The result is
    /// closed, even where it reaches [`Timestamp::MAX`].
    #[must_use]
    pub fn complement(&self) -> Self {
        let spans = difference_spans(
            self.observation_time.map(ObservationTime::span).as_slice(),
            &self.spans,
        );

        Self {
            unit: self.unit,
            ..Self::from_parts(
                labels::complement(&self.label),
                spans,
                self.observation_time,
            )
        }
    }

    /// Cut the spans to the observation time, restoring the total, and fit
    /// an open span to it.
    pub(super) fn clip(&mut self) {
        let spans = intersection_spans(
            &self.spans,
            self.observation_time.map(ObservationTime::span).as_slice(),
        );
        let (open, unit) = (self.open, self.unit);
        *self = Self::from_parts(self.label.clone(), spans, self.observation_time);
        self.open = open;
        self.unit = unit;
        self.fit_open_span();
    }
}
