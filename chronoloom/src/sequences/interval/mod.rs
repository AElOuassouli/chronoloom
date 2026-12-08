//! A normalized timeline of the spans during which one state was active.

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::sequences::extent::Extent;
use crate::sequences::Unit;

use self::normalization::{normalize, span_ticks, OVERFLOW};

mod accessors;
mod input;
mod labels;
mod mutation;
pub(crate) mod normalization;
mod ongoing;
pub(crate) mod operations;
mod slice;
mod traits;
mod transform;

pub(crate) use self::input::{sort_intervals, Bounds};

/// The spans during which one state was active, in canonical form.
///
/// Every span in a sequence means the same thing, so the sequence describes a
/// single state over time rather than a collection of unrelated intervals. It
/// is kept **normalized**: sorted by start, pairwise disjoint, and with no two
/// spans left touching. Overlapping and touching spans are merged as they
/// arrive, since `[0, 5)` and `[5, 9)` together cover exactly `[0, 9)` — the
/// same rule [`TimeIntervalEvent::union`] applies to a pair.
///
/// # Coverage, not history
///
/// Normalization means a sequence records *which instants are covered*, not
/// which spans were inserted. Two timelines of the same state are equal exactly
/// when they cover the same instants over the same extent, and are open from
/// the same instant or both closed, however they were built ([`covers_same`]
/// asks about the coverage alone), and [`len`]
/// counts the spans that remain after merging rather than the number inserted.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::TimeIntervalSequence;
///
/// let piecemeal = TimeIntervalSequence::from_spans("up", vec![
///     TimeIntervalEvent::span(0, 5)?,
///     TimeIntervalEvent::span(5, 10)?,
///     TimeIntervalEvent::span(2, 7)?,
/// ]);
/// let whole = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10)?]);
///
/// // Three spans in, one span out — and the two timelines are the same.
/// assert_eq!(piecemeal.len(), 1);
/// assert_eq!(piecemeal, whole);
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # An open last span
///
/// The state may still be active: [`start_at`] opens a span that has started
/// and not ended yet, whose end is *unknown*, the "until changed" of temporal
/// databases. Openness belongs to the timeline, not to a span: a
/// [`TimeIntervalEvent`] always has both bounds, and one that ends at
/// [`Timestamp::MAX`] is an ordinary span covered until the end of time.
///
/// The open span is known only where the timeline was [`observed`], and
/// only up to a gap: it covers the run of the extent holding the instant it
/// was opened, from that instant on, and the instants after that run are
/// unknown, since it may have ended in the gap. A start leaves the later runs
/// out of the extent, and so do [`with_observed`] and loading a saved
/// timeline. The extent of everything, the default, is no claim about the
/// future: a start, or [`with_observed`] on an open timeline, cuts it at the
/// open instant, so the open span is known there only. Its stored part ends
/// where that run does, and growing the run with an [`insert`] extends it;
/// narrowing the extent with [`observe`] or [`slice`] cuts it, and it stays
/// open, covering only the first run of the extent reaching past its open
/// instant when the narrowing splits it. [`end_at`] closes it at the instant given,
/// even one past the extent, which grows the extent to that end: starting at
/// `s` then ending at `e` covers what inserting `[s, e)` covers, with the
/// same extent when the start left nothing unknown. [`active_duration`]
/// counts the open span up to the end of its run.
///
/// Only the last span may be open. [`insert`] refuses a span ending after the
/// instant the open span was opened, whether the start came in an earlier
/// call, or in the same batch given to [`Sequence::record_batch`]; a span
/// ending at or before it is accepted, and merges into the open span when it
/// touches it. A start at the end of the last span re-opens it: the two read
/// as one span, but [`end_at`] refuses an end at or before the start, so the
/// span recorded before is never cut.
/// A closed span reaching [`Timestamp::MAX`] is not open.
///
/// The set operations carry openness through: their result is open when it is
/// ongoing because an operand is, reading an open operand as active until an
/// end not known yet and a closed one by what its extent says of the end of
/// time, known up to it or unknown. A [`union`] is open when an operand is
/// open and neither is known active to the end of time, since the instant the
/// earliest open operand was opened. An [`intersection`] is open when both
/// operands are open, or one is open and the other known active to the end of
/// time, since the later of the instants they hold from. A [`difference`] is
/// open when this timeline is open and `other` known inactive to the end of
/// time, and a [`symmetric_difference`] when one operand is open and the other
/// known inactive to the end of time. [`complement`] and [`transform`] give a
/// closed timeline: the complement of an open span is inactive until an end
/// not known yet, then unknown, which no open span says.
///
/// The derived open span is opened at that instant, which may be later than
/// the instants its operands were opened at: it cannot be closed before its
/// own start, although an operand can. What the operands record whatever the
/// end, their closed spans and what they recorded across their open
/// instants, is what the result records from its open instant on, so
/// closing it keeps it. That is one block from the open instant at most: when
/// it is more, a span apart from the open one that an end would cut off, the
/// result is closed. Openness is decided by each operation from its operands,
/// so two expressions with the same spans and extent may differ in it:
/// `a.union(&a.union(&b))` may be open where `a.union(&b)` is closed.
/// [`slice`], [`observe`], [`with_observed`] and loading a saved timeline keep
/// an open span open; every other operation on closed timelines gives a closed
/// one.
///
/// ```
/// use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
/// use chronoloom::sequences::{Extent, TimeIntervalSequence};
///
/// let mut up = TimeIntervalSequence::new("up")
///     .with_observed(Extent::from_spans(vec![TimeIntervalEvent::span(0, 100)?]));
/// up.start_at(10)?;
///
/// // Known active up to the extent's end, unknown after it.
/// assert!(up.is_open());
/// assert_eq!(up.last().map(TimeIntervalEvent::bounds), Some((10, 100)));
/// assert!(!up.is_observed(150));
///
/// assert_eq!(
///     up.insert(TimeIntervalEvent::span(20, 30)?),
///     Err(IntervalError::AfterOpenSpan { open: 10, start: 20 }),
/// );
///
/// // Ending past the extent closes the span there and grows the extent.
/// up.end_at(120)?;
/// assert!(!up.is_open());
/// assert_eq!(up.last().map(TimeIntervalEvent::bounds), Some((10, 120)));
/// # Ok::<(), IntervalError>(())
/// ```
///
/// # What the timeline describes
///
/// No span carries a value, because every span means the same thing: the value
/// belongs to the timeline as a whole. That is the [`label`], a plain string
/// naming the state this is the timeline *of*, and the timeline's identity.
/// There is no such thing as a timeline without one, which is why the
/// constructors ask for the label before they ask for spans, and
/// [`set_label`] replaces it.
///
/// An operation gives its result a default label written out of its
/// operands' labels: `A ∪ B`, `A ∩ B`, `A \ B` and `A △ B` for the set
/// operations, `¬A` for the [`complement`], and `A[alpha, beta]` for a
/// [`transform`], `A` itself for `[0, 0]`. An operand whose label holds a
/// space outside parentheses and square brackets, or whose brackets are
/// unbalanced, is grouped, so the result
/// reads one way: `(A ∪ B) ∩ C`, and so is a complement under a transform,
/// `(¬A)[1, 2]`. The label is a description, not a recipe:
/// a chain of one operation is grouped too, `(A ∪ B) ∪ C`, and the result can
/// be given a label of its own with [`set_label`].
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::TimeIntervalSequence;
///
/// let a = TimeIntervalSequence::from_spans("A", vec![TimeIntervalEvent::span(0, 10)?]);
/// let b = TimeIntervalSequence::from_spans("B", vec![TimeIntervalEvent::span(20, 30)?]);
///
/// let either = a.transform(1, 2)?.union(&b);
/// assert_eq!(either.label(), "A[1, 2] ∪ B");
/// assert_eq!(either.intersection(&b).label(), "(A[1, 2] ∪ B) ∩ B");
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// Because the label is part of what a sequence *is*, it is part of equality
/// too: two timelines are equal when they describe the same thing *and* cover
/// the same instants. `up` and `reachable` are two states even on a day they
/// coincided, so they are never equal — [`covers_same`] is the question that
/// asks only the second half.
///
/// A timeline may also name a [`Unit`], with [`set_unit`], as every sequence
/// may. A timeline holds no values, so its unit is a statement the caller
/// attaches, which `chronoloom` keeps, compares and carries through the set
/// operations without interpreting it; it is never the unit of the instants.
/// A new timeline has none. The set operations keep the unit when both
/// operands have the same one, and give none otherwise; every other operation
/// keeps it. Equality includes it, and [`covers_same`] does not.
///
/// # What was observed
///
/// A timeline also knows the instants it was observed over, its
/// [`observed`] [`Extent`], so that "inactive" can be told from "not observed"
/// with [`is_observed`]. It starts as everything, and the set operations,
/// [`transform`] and [`complement`] carry it through three-valued logic: see
/// [`Extent`] for what each result is known over. Equality includes the extent;
/// [`covers_same`] does not.
///
/// # Active duration
///
/// The sequence carries the total time it covers as it goes, so
/// [`active_duration`] is a read rather than a walk. Normalization is what
/// makes that total meaningful: because the spans are disjoint, it is their
/// plain sum, and an instant covered by three overlapping inserts still counts
/// once.
///
/// # Transforming a timeline
///
/// [`transform`] moves every span's bounds — `alpha` the lower, `beta` the
/// upper — turning `[s, e)` into `[s + alpha, e + beta)`. Only the difference
/// `delta = alpha - beta` decides what happens structurally: a span survives
/// exactly when it is wider than `delta`, and a gap of `g` closes exactly when
/// `g + delta <= 0`. So one call either narrows or widens, never both. A call
/// that can drop spans (`delta > 0`) also widens every gap and can merge
/// nothing; a call that can merge (`delta < 0`) also widens every span and can
/// drop nothing.
///
/// The spans it moves are the normalized ones, so `[0, 5)` and `[5, 10)` are
/// one `[0, 10)` span by the time it sees them, and a narrowing takes one
/// span's worth of time from them rather than two. For the same reason
/// transforms compose (`A[a1, b1][a2, b2]` covers what `A[a1 + a2, b1 + b2]`
/// covers) only while nothing merges or vanishes: both discard structure no
/// later transform can recover. The label records each call as it was made,
/// `A[1, 2][3, 4]`, rather than folding them into one.
///
/// The result's [`observed`] extent holds every instant whose answer is
/// decided. At `t` the result reads the closed window from
/// `t - max(alpha, beta)` to `t - min(alpha, beta)`: widening is known where
/// the window holds an active instant or lies wholly inside the extent, and
/// narrowing where the window is wholly active or holds an instant known
/// inactive.
///
/// [`active_duration`]: TimeIntervalSequence::active_duration
/// [`end_at`]: TimeIntervalSequence::end_at
/// [`observe`]: TimeIntervalSequence::observe
/// [`start_at`]: TimeIntervalSequence::start_at
/// [`with_observed`]: TimeIntervalSequence::with_observed
/// [`label`]: TimeIntervalSequence::label
/// [`set_label`]: TimeIntervalSequence::set_label
/// [`set_unit`]: TimeIntervalSequence::set_unit
/// [`complement`]: TimeIntervalSequence::complement
/// [`covers_same`]: TimeIntervalSequence::covers_same
/// [`difference`]: TimeIntervalSequence::difference
/// [`intersection`]: TimeIntervalSequence::intersection
/// [`symmetric_difference`]: TimeIntervalSequence::symmetric_difference
/// [`union`]: TimeIntervalSequence::union
/// [`insert`]: TimeIntervalSequence::insert
/// [`Sequence::record_batch`]: crate::sequences::Sequence::record_batch
/// [`is_observed`]: TimeIntervalSequence::is_observed
/// [`observed`]: TimeIntervalSequence::observed
/// [`len`]: TimeIntervalSequence::len
/// [`slice`]: TimeIntervalSequence::slice
/// [`transform`]: TimeIntervalSequence::transform
#[derive(Debug, Clone)]
pub struct TimeIntervalSequence {
    /// Normalized: sorted by start, pairwise disjoint, and never touching — so
    /// `spans[i].end() < spans[i + 1].start()` strictly, for every adjacent
    /// pair. Every method restores this before returning.
    spans: Vec<TimeIntervalEvent<()>>,
    /// Total ticks covered by `spans`. Disjointness makes this their plain sum,
    /// with no instant counted twice; every method that touches `spans` updates
    /// it in the same breath.
    active_duration: u64,
    /// The label: the state this is the timeline of, and the sequence's
    /// identity. Never absent: a timeline that did not say what it describes
    /// would be a list of spans, not a state over time.
    label: String,
    /// The instants this was observed over. `spans` always lies inside it:
    /// whatever sets the extent clips the spans, and inserting past it grows it.
    observed: Extent,
    /// The open last span, `None` when every span is closed.
    open: Option<OpenSpan>,
    /// The unit the timeline names, `None` when it does not say.
    unit: Option<Unit>,
}

/// The open last span of a timeline.
///
/// Its `start` is the start of the span holding it: a span touching or
/// overlapping it from before has merged into it, so reading the timeline
/// sees one span. Its `since` is the instant it was (re-)opened, which no merge
/// moves, so an end before it is refused rather than cutting into the spans
/// recorded before. The spans from `since` on are exactly the observed
/// instants from it on.
///
/// A saved or derived timeline may know the state active over
/// `[since, recorded_until)` whatever the end: an end before `recorded_until`
/// keeps that part. It lies inside the extent, and is empty,
/// `recorded_until == since`, otherwise. [`insert`] never adds to it, since it
/// refuses a span reaching past `since`.
///
/// [`insert`]: TimeIntervalSequence::insert
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenSpan {
    start: Timestamp,
    since: Timestamp,
    recorded_until: Timestamp,
}

impl OpenSpan {
    /// A span opened at `at`, holding nothing recorded yet.
    const fn at(at: Timestamp) -> Self {
        Self {
            start: at,
            since: at,
            recorded_until: at,
        }
    }
}

impl TimeIntervalSequence {
    /// Create an empty timeline of the state `label`.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            spans: Vec::new(),
            active_duration: 0,
            label: label.into(),
            observed: Extent::everything(),
            open: None,
            unit: None,
        }
    }

    /// Build a timeline of `label` from spans already in hand.
    ///
    /// The usual way to create one when the data exists up front. The spans may
    /// be in any order and may overlap freely; they are sorted once, in place,
    /// then merged into canonical form in a single pass.
    #[must_use]
    pub fn from_spans(label: impl Into<String>, spans: Vec<TimeIntervalEvent<()>>) -> Self {
        Self::from_parts(label.into(), normalize(spans), Extent::everything())
    }

    /// Wrap spans that are already in canonical form, under a label, as a
    /// closed timeline.
    ///
    /// Crate-private and unchecked: the caller must have produced them sorted,
    /// disjoint, and non-touching. Every use here either folds through
    /// [`absorb`] or walks two already-normalized sequences in order, both of
    /// which produce canonical output — so re-sorting would be wasted work.
    ///
    /// The one pass this does make is totalling the duration. Every caller is
    /// already linear in the spans, so it costs nothing asymptotically, and
    /// funnelling them all through here means no construction path can forget
    /// the total, or forget to say what the timeline describes.
    pub(crate) fn from_parts(
        label: String,
        spans: Vec<TimeIntervalEvent<()>>,
        observed: Extent,
    ) -> Self {
        let active_duration = spans.iter().fold(0u64, |total, span| {
            total.checked_add(span_ticks(span)).expect(OVERFLOW)
        });

        Self {
            spans,
            active_duration,
            label,
            observed,
            open: None,
            unit: None,
        }
    }
}
