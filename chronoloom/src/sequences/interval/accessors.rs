//! Reading a timeline: what it describes, how much it covers, and what sits at
//! a given instant.

use std::slice;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::sequences::attribute::{Attribute, SetOperation};
use crate::sequences::extent::Extent;

use super::operations::{difference_spans, intersection_spans};

use super::TimeIntervalSequence;

impl TimeIntervalSequence {
    /// What this timeline is the timeline of.
    ///
    /// See [the type documentation][what] for how a derived timeline comes by
    /// its description.
    ///
    /// [what]: TimeIntervalSequence#what-the-timeline-describes
    #[must_use]
    pub const fn attribute(&self) -> &Attribute {
        &self.attribute
    }

    /// Describe this timeline by an attribute given outright, forgetting how it
    /// was derived.
    ///
    /// Giving a derived timeline an outright attribute replaces the whole
    /// expression — including the [`transformation`], which the old description
    /// was measured against and the new one is not.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 100)?]);
    /// let busy = TimeIntervalSequence::from_spans("busy", vec![TimeIntervalEvent::span(10, 20)?]);
    ///
    /// let mut idle = up.difference(&busy);
    /// assert_eq!(idle.to_string(), "up \\ busy");
    ///
    /// idle.set_attribute("idle");
    /// assert_eq!(idle.to_string(), "idle");
    /// assert_eq!(idle.transformation(), (0, 0));
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    ///
    /// [`transformation`]: TimeIntervalSequence::transformation
    pub fn set_attribute(&mut self, attribute: impl Into<String>) {
        self.attribute = Attribute::name(attribute);
        self.transformation = (0, 0);
    }

    /// The `[alpha, beta]` shift [`transform`] has applied so far, `(0, 0)`
    /// until one does.
    ///
    /// [`transform`]: TimeIntervalSequence::transform
    #[must_use]
    pub const fn transformation(&self) -> (Timestamp, Timestamp) {
        self.transformation
    }

    /// How this timeline describes itself, as an owned `String` — the same text
    /// [`Display`] writes.
    ///
    /// [`Display`]: core::fmt::Display
    #[must_use]
    pub fn label(&self) -> String {
        self.to_string()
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

    /// How this timeline enters an operation: its attribute, carrying whatever
    /// it has been transformed by.
    ///
    /// The result of an operation has no transformation of its own, so an
    /// operand's has to be written into the description at the moment it is
    /// combined — which is exactly what makes `A[1, 2] ∪ B` say something
    /// `A ∪ B` would not.
    pub(crate) fn folded_attribute(&self) -> Attribute {
        let (alpha, beta) = self.transformation;

        self.attribute.clone().transformed(alpha, beta)
    }

    /// The description of `self` and `other` put through `operation`.
    pub(super) fn combined_attribute(&self, operation: SetOperation, other: &Self) -> Attribute {
        Attribute::combined(operation, self.folded_attribute(), other.folded_attribute())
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
    /// counts up to the end of the observed extent, where what is known of it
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

    /// The instant the open span was (re-)opened, and the end of what spans
    /// inserted across that instant recorded after it, `None` when every span
    /// is closed. How a saved timeline keeps them.
    #[cfg(feature = "serde")]
    pub(crate) fn open_since(&self) -> Option<(Timestamp, Timestamp)> {
        self.open.map(|open| (open.since, open.recorded_until))
    }

    /// Whether the last span is open: started and not ended yet.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The instants this timeline was observed over.
    #[must_use]
    pub const fn observed(&self) -> &Extent {
        &self.observed
    }

    /// Whether `timestamp` was observed, so that not being active there means
    /// inactive rather than unknown.
    #[must_use]
    pub fn is_observed(&self, timestamp: Timestamp) -> bool {
        self.observed.contains(timestamp)
    }

    /// This timeline observed over `extent` instead: the extent is set and the
    /// spans are cut to it. An open span stays open, and covers the first run
    /// of `extent` reaching past the instant it was opened, the run holding it
    /// when it is observed; the runs after it are left out of the extent,
    /// unknown. An open span cannot be observed to the end of time: the extent
    /// of everything, `[i64::MIN, i64::MAX)` however it is built, is read as
    /// the default, no claim about the future, and cut after the open instant.
    #[must_use]
    pub fn with_observed(mut self, extent: Extent) -> Self {
        self.observed = extent;
        self.forget_after_open_run();
        self.clip();
        self.settle_open_span();
        self
    }

    /// Narrow the extent to its overlap with `extent`, cutting the spans to it.
    /// An open span stays open; where the narrowing splits the run it covers,
    /// the runs after the first one past its open instant are left out,
    /// unknown.
    pub fn observe(&mut self, extent: &Extent) {
        self.observed.narrow(extent);
        self.forget_after_open_run();
        self.clip();
    }

    /// The instants observed and not active, as a timeline of the opposite
    /// state `¬A`, observed over the same extent. The result is closed, even
    /// where it reaches [`Timestamp::MAX`].
    #[must_use]
    pub fn complement(&self) -> Self {
        let spans = difference_spans(self.observed.as_slice(), &self.spans);

        Self::from_parts(
            Attribute::complement(self.folded_attribute()),
            (0, 0),
            spans,
            self.observed.clone(),
        )
    }

    /// Cut the spans to the extent, restoring the total. An open span stays
    /// open.
    pub(super) fn clip(&mut self) {
        let spans = intersection_spans(&self.spans, self.observed.as_slice());
        let open = self.open;
        *self = Self::from_parts(
            self.attribute.clone(),
            self.transformation,
            spans,
            std::mem::take(&mut self.observed),
        );
        self.open = open;
        self.fit_open_span();
    }
}
