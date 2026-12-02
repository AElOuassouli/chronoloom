//! Changing a timeline, each method restoring the normalized invariant
//! and the covered total before it returns.

use crate::primitives::{IntervalError, TimeIntervalEvent, Timestamp};
use crate::sequences::extent::Extent;

use super::normalization::{span_ticks, OVERFLOW, UNDERFLOW};
use super::operations::{intersection_spans, union_spans};
use super::{OpenSpan, TimeIntervalSequence};

impl TimeIntervalSequence {
    /// Drop every span, leaving the sequence covering nothing, with no open
    /// span.
    pub fn clear(&mut self) {
        self.spans.clear();
        self.active_duration = 0;
        self.open = None;
    }

    /// Mark `span` as covered, merging it into what is already there.
    ///
    /// Spans that overlap **or merely touch** the new one are absorbed into a
    /// single span, since touching spans leave no instant between them.
    /// Inserting a span already covered changes nothing. Logarithmic to locate,
    /// then a shift.
    ///
    /// [`active_duration`] grows by the instants this span newly covers, so
    /// re-inserting covered ground leaves it alone.
    ///
    /// # Errors
    ///
    /// When the timeline ends with an open span, `span` must end at or before
    /// the instant it was (re-)opened, whichever way the inputs are cut into
    /// calls or updates: the error is the one an [update] holding both the
    /// start and the span gives. Nothing is changed when it returns one of
    /// these:
    ///
    /// - [`IntervalError::AfterOpenSpan`] when `span` starts after that
    ///   instant: only the last span may be open;
    /// - [`IntervalError::StartBeforeLastEnd`] when `span` starts at or before
    ///   that instant and ends after it: in time order the span comes first,
    ///   and the start is then before its end, as [`start_at`] refuses it.
    ///
    /// A span ending at or before that instant is accepted; one touching or
    /// overlapping the open span merges into it, and the extent it grows
    /// extends the open span.
    ///
    /// ```
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let mut uptime = TimeIntervalSequence::new("uptime");
    /// uptime.insert(TimeIntervalEvent::span(0, 5)?)?;
    /// uptime.insert(TimeIntervalEvent::span(20, 30)?)?;
    ///
    /// // Touching the first span: no instant separates them, so they merge.
    /// uptime.insert(TimeIntervalEvent::span(5, 9)?)?;
    /// assert_eq!(uptime[0].bounds(), (0, 9));
    ///
    /// // A span reaching across the gap swallows both.
    /// uptime.insert(TimeIntervalEvent::span(7, 25)?)?;
    /// assert_eq!(uptime.len(), 1);
    /// assert_eq!(uptime[0].bounds(), (0, 30));
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    ///
    /// [`active_duration`]: TimeIntervalSequence::active_duration
    /// [`start_at`]: TimeIntervalSequence::start_at
    /// [update]: crate::stream_system::Update
    pub fn insert(&mut self, span: TimeIntervalEvent<()>) -> Result<(), IntervalError> {
        if let Some(open) = self.open.filter(|open| span.end() > open.since) {
            // The error an update holding both the start and the span gives:
            // in time order, a span starting at the open instant or before
            // comes first, and the start is then before its end.
            return Err(if span.start() > open.since {
                IntervalError::AfterOpenSpan {
                    open: open.since,
                    start: span.start(),
                }
            } else {
                IntervalError::StartBeforeLastEnd {
                    end: span.end(),
                    start: open.since,
                }
            });
        }

        // An event is evidence that its instants were observed.
        let grew = !self.observed.covers(span.start(), span.end());
        self.observed.grow(&[span]);

        // Both comparisons are non-strict, which is what makes merely touching
        // spans merge rather than sit adjacent. The invariant makes everything
        // between these two indices a contiguous run.
        let absorb_from = self
            .spans
            .partition_point(|existing| existing.end() < span.start());
        let absorb_to = self
            .spans
            .partition_point(|existing| existing.start() <= span.end());

        if absorb_from == absorb_to {
            // The span landed in a gap, so all of it is newly covered.
            self.active_duration = self
                .active_duration
                .checked_add(span_ticks(&span))
                .expect(OVERFLOW);
            self.spans.insert(absorb_from, span);
            self.follow_open_span(grew);
            return Ok(());
        }

        let start = self.spans[absorb_from].start().min(span.start());
        let end = self.spans[absorb_to - 1].end().max(span.end());
        let merged = TimeIntervalEvent::raw(start, end);

        // The merged span covers everything the absorbed run did and possibly
        // more, so trade the run's total for the whole. Swapping the two rather
        // than working out what is new keeps this free of the overlap
        // arithmetic `partition_point` already settled.
        let absorbed = self.spans[absorb_from..absorb_to]
            .iter()
            .fold(0u64, |total, existing| {
                total.checked_add(span_ticks(existing)).expect(OVERFLOW)
            });
        self.active_duration = self
            .active_duration
            .checked_sub(absorbed)
            .expect(UNDERFLOW)
            .checked_add(span_ticks(&merged))
            .expect(OVERFLOW);

        self.spans.splice(absorb_from..absorb_to, [merged]);
        self.follow_open_span(grew);
        Ok(())
    }

    /// Open a new last span at `at`: the state became active then, and its end
    /// is not known yet.
    ///
    /// The instant `at` is observed, so the [`observed`] extent grows to hold
    /// it, and no further: the open span covers the run of the extent holding
    /// `at`, from `at` on, and is unknown after it (see [the type
    /// documentation][open]). The runs after it are left out of the extent,
    /// since the span may have ended in the gap before them, and the extent of
    /// everything, the default, is cut at `at`: a start alone says nothing of
    /// the instants after it. A start at the end of the last span re-opens that
    /// span, since the two would touch: reading the timeline sees one span,
    /// and [`open_start`] is that span's start, but the span was re-opened at
    /// `at`, and [`end_at`] refuses an end at or before it. Ending it later with
    /// [`end_at`] covers what inserting the whole span covers.
    ///
    /// # Errors
    ///
    /// Nothing is changed when it returns one of these:
    ///
    /// - [`IntervalError::AfterOpenSpan`] when a span is already open;
    /// - [`IntervalError::StartBeforeLastEnd`] when `at` is before the end of
    ///   the last span, since starts and ends arrive in time order;
    /// - [`IntervalError::EndNotAfterStart`] when `at` is [`Timestamp::MAX`],
    ///   the one instant a span cannot start at.
    ///
    /// ```
    /// use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let mut up = TimeIntervalSequence::new("up");
    /// up.start_at(10)?;
    /// assert_eq!(up.start_at(12), Err(IntervalError::AfterOpenSpan { open: 10, start: 12 }));
    ///
    /// // On the default extent, known at the start only: unknown after it.
    /// assert_eq!(up.active_duration(), 1);
    /// assert!(up.is_observed(10) && !up.is_observed(11));
    ///
    /// up.end_at(20)?;
    /// assert_eq!(up.last().map(TimeIntervalEvent::bounds), Some((10, 20)));
    /// assert!(!up.is_observed(20));
    /// assert_eq!(up.start_at(15), Err(IntervalError::StartBeforeLastEnd { end: 20, start: 15 }));
    /// # Ok::<(), IntervalError>(())
    /// ```
    ///
    /// [`end_at`]: TimeIntervalSequence::end_at
    /// [`observed`]: TimeIntervalSequence::observed
    /// [`open_start`]: TimeIntervalSequence::open_start
    /// [open]: TimeIntervalSequence#an-open-last-span
    pub fn start_at(&mut self, at: Timestamp) -> Result<(), IntervalError> {
        if let Some(open) = self.open {
            return Err(IntervalError::AfterOpenSpan {
                open: open.since,
                start: at,
            });
        }
        if let Some(last) = self.spans.last() {
            if at < last.end() {
                return Err(IntervalError::StartBeforeLastEnd {
                    end: last.end(),
                    start: at,
                });
            }
        }
        if at == Timestamp::MAX {
            return Err(IntervalError::EndNotAfterStart { start: at, end: at });
        }

        // The start is evidence that its instant was observed, and of nothing
        // after it. No span reaches past `at`, so cutting the extent after it
        // cuts no span.
        self.observed.grow(&[TimeIntervalEvent::raw(at, at + 1)]);
        self.open = Some(OpenSpan::at(at));
        self.forget_after_open_run();
        self.settle_open_span();
        Ok(())
    }

    /// Close the open last span at `at`, the first instant the state is no
    /// longer active.
    ///
    /// The span becomes `[since, at)`, from the instant it was (re-)opened, as
    /// though it had been inserted whole: the [`observed`] extent grows to hold
    /// it, so an end past the extent is accepted, and it covers a gap the
    /// start left unknown. Ending at
    /// [`Timestamp::MAX`] closes the span too, covered until the end of time.
    /// The spans recorded before it stay as they were, and so does what a
    /// derived or loaded open span recorded past `at`.
    ///
    /// # Errors
    ///
    /// Returns [`IntervalError::NoOpenSpan`] when no span is open at `at`: none
    /// is open, or `at` is not after the instant the open span was (re-)opened,
    /// since a span lasts at least one tick and ends arrive in time order. A
    /// start at the end of the last span re-opens it, and an end before that
    /// start is refused too, rather than cutting into the span recorded before.
    /// Nothing is changed then.
    ///
    /// ```
    /// use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
    /// use chronoloom::sequences::TimeIntervalSequence;
    ///
    /// let mut up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(10, 20)?]);
    /// up.start_at(20)?;
    /// assert_eq!(up.open_start(), Some(10));
    ///
    /// // `[10, 20)` was recorded before the span was re-opened at 20.
    /// assert_eq!(up.end_at(15), Err(IntervalError::NoOpenSpan { end: 15 }));
    ///
    /// up.end_at(25)?;
    /// assert!(up.covers_same(&TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(10, 25)?])));
    /// # Ok::<(), IntervalError>(())
    /// ```
    ///
    /// [`observed`]: TimeIntervalSequence::observed
    pub fn end_at(&mut self, at: Timestamp) -> Result<(), IntervalError> {
        let Some(open) = self.open.filter(|open| at > open.since) else {
            return Err(IntervalError::NoOpenSpan { end: at });
        };

        // Every instant from `since` on is a stored part of the open span: cut
        // the spans there, then put back the closed span and what was recorded.
        let first = self.spans.partition_point(|span| span.end() <= open.since);
        let mut dropped = 0u64;
        if let Some(holding) = self.spans.get_mut(first) {
            if holding.start() < open.since {
                let kept = TimeIntervalEvent::raw(holding.start(), open.since);
                dropped = span_ticks(holding) - span_ticks(&kept);
                *holding = kept;
            }
        }
        let cut = self.spans.partition_point(|span| span.start() < open.since);
        dropped = self.spans.drain(cut..).fold(dropped, |total, span| {
            total.checked_add(span_ticks(&span)).expect(OVERFLOW)
        });
        self.active_duration = self.active_duration.checked_sub(dropped).expect(UNDERFLOW);
        self.open = None;

        self.insert(TimeIntervalEvent::raw(open.since, at))?;
        if open.recorded_until > at {
            self.insert(TimeIntervalEvent::raw(at, open.recorded_until))?;
        }
        Ok(())
    }

    /// Open the timeline's last span at `start`, read back from a saved
    /// timeline: unchecked, and extended over the first run of the extent past
    /// `start`, absorbing the spans there, the runs after it left out of the
    /// extent as after a start. The closed span holding `start`,
    /// even one starting there, is what was recorded across it.
    #[cfg(feature = "serde")]
    pub(crate) fn reopen(&mut self, start: Timestamp) {
        let mut open = OpenSpan::at(start);
        if let Some(holding) = self.at(start) {
            open.recorded_until = holding.end();
        }
        self.open = Some(open);
        self.forget_after_open_run();
        self.clip();
        self.settle_open_span();
    }

    /// Restore the open span's invariant after an insert: in full when the
    /// extent grew, and otherwise only its start, since a span inside the
    /// extent adds no instant after the open instant that it does not cover
    /// already. Logarithmic then.
    fn follow_open_span(&mut self, grew: bool) {
        if grew {
            self.settle_open_span();
        } else {
            self.follow_open_start();
        }
    }

    /// Move the start of the open span to the start of the span holding the
    /// instant it was opened, or to that instant when no span holds it.
    pub(super) fn follow_open_start(&mut self) {
        let Some(since) = self.open.map(|open| open.since) else {
            return;
        };
        let start = self.at(since).map_or(since, TimeIntervalEvent::start);
        if let Some(open) = &mut self.open {
            open.start = start;
        }
    }

    /// Restore the open span's invariant after the extent narrowed: what was
    /// recorded across the open instant lies inside the extent, up to the end
    /// of the observed run holding that instant, and the start follows the
    /// spans that are left.
    pub(super) fn fit_open_span(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let run_end = self
            .observed
            .as_slice()
            .iter()
            .find(|run| run.start() <= open.since && open.since < run.end())
            .map(TimeIntervalEvent::end);
        open.recorded_until = run_end.map_or(open.since, |end| open.recorded_until.min(end));
        self.follow_open_start();
    }

    /// Cut the extent after the first observed run reaching past the instant
    /// the open span was opened, the run holding it when it is observed: what
    /// happened in a later run is unknown, since the span may have ended in the
    /// gap before it. The extent of everything is no claim about the future, so
    /// it is cut after that instant. Only the extent is cut; the caller cuts the
    /// spans to it.
    pub(super) fn forget_after_open_run(&mut self) {
        let Some(since) = self.open.map(|open| open.since) else {
            return;
        };
        let runs = self.observed.as_slice();
        let cut = if self.observed == Extent::everything() {
            since.saturating_add(1)
        } else {
            let first = runs.partition_point(|run| run.end() <= since);
            runs.get(first).map_or(since, TimeIntervalEvent::end)
        };
        if runs.last().is_some_and(|run| run.end() > cut) {
            self.observed
                .narrow(&Extent::from_normalized(vec![TimeIntervalEvent::raw(
                    Timestamp::MIN,
                    cut,
                )]));
        }
    }

    /// Restore the open span's invariant after the spans or the extent changed:
    /// it covers every observed instant from the instant it was opened on, and
    /// starts where the span holding that instant does.
    pub(super) fn settle_open_span(&mut self) {
        let Some(since) = self.open.map(|open| open.since) else {
            return;
        };
        if since == Timestamp::MAX {
            return;
        }
        let tail = intersection_spans(
            &[TimeIntervalEvent::raw(since, Timestamp::MAX)],
            self.observed.as_slice(),
        );
        let spans = union_spans(&self.spans, &tail);
        self.active_duration = spans.iter().fold(0u64, |total, span| {
            total.checked_add(span_ticks(span)).expect(OVERFLOW)
        });
        self.spans = spans;
        self.follow_open_start();
    }

    /// Remove the span at position `index` and return it.
    ///
    /// Removing a span from a disjoint set leaves it disjoint, so the rest of
    /// the sequence is untouched. [`active_duration`] drops by exactly what the
    /// removed span covered, since no other span shared any of it. Removing a
    /// part of the open span closes it: what is left of it stays, closed.
    ///
    /// # Panics
    ///
    /// If `index` is past the end, like `Vec::remove`.
    ///
    /// [`active_duration`]: TimeIntervalSequence::active_duration
    pub fn remove(&mut self, index: usize) -> TimeIntervalEvent<()> {
        let removed = self.spans.remove(index);
        if self.open.is_some_and(|open| removed.start() >= open.start) {
            self.open = None;
        }
        self.active_duration = self
            .active_duration
            .checked_sub(span_ticks(&removed))
            .expect(UNDERFLOW);

        removed
    }
}
