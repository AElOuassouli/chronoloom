//! A state described as data: a tree of formulas that denotes a timeline.

use core::fmt;
use core::ops::Not;

use crate::primitives::Timestamp;
#[cfg(doc)]
use crate::sequences::TimeIntervalSequence;
use crate::store::StreamId;
#[cfg(doc)]
use crate::stream_system::StreamSystem;

use super::condition::Pattern;

/// What a state is, as a tree: every node denotes a timeline, with an extent.
///
/// Leaves read the streams of a [`StreamSystem`] and inner nodes combine what the leaves
/// denote with the set algebra of [`TimeIntervalSequence`], so a formula is
/// data about a timeline rather than a procedure that builds one. It can be
/// compared, cloned, printed, normalized and evaluated against any system, and
/// a [`Processor`](crate::processor::Processor) is one recipe built on one.
///
/// | Variant | Active | Written |
/// |---|---|---|
/// | `State(stream)` | wherever the timeline `stream` is, as is | `up` |
/// | `Between { start, end }` | from a point matching `start` until the next one matching `end` | `between(motion = "start", motion = "end")` |
/// | `While { pattern, timeout }` | while the last sample of `pattern.stream` matches (sample and hold), for at most `timeout` ticks after it if there is one | `while(count > 5)`, `while(count > 5, within 30)` |
/// | `Occurs(pattern)` | on `[t, t + 1)` for each matching point | `occurs(door = "open")` |
/// | `Not(f)` | where `f` is observed and not active | `¬f` |
/// | `And(fs)` / `Or(fs)` | where all / any of the `fs` are | `f ∧ g`, `f ∨ g` |
/// | `Shift { formula, alpha, beta }` | `formula` with every span `[s, e)` moved to `[s + alpha, e + beta)` | `f[alpha, beta]` |
///
/// A threshold (`count > 5`) is `While`, a range ("between this and that") is
/// `While` with [`Condition::Within`], and a stream of starts and ends is `Between`.
/// Holding an event for `h` ticks is `Shift { Occurs(p), 0, h - 1 }`, which
/// needs no variant of its own: [`hold`](Formula::hold) builds it, and holds
/// that overlap or touch merge into one span like any other timeline.
///
/// # Three-valued
///
/// Every node denotes a [`TimeIntervalSequence`]: each instant is active,
/// inactive or unknown, and the node's extent says where it is known. `Not`,
/// `And`, `Or` and `Shift` call [`complement`], [`intersection`], [`union`] and
/// [`transform`], so they mean exactly what those mean, extent included, and an
/// empty `And` is active everywhere while an empty `Or` is active nowhere, both
/// observed everywhere. One difference: a `Shift` never fails. A bound at
/// either end of the timestamp range stands for "without end" and stays put,
/// as an extent's does, and any other bound saturates. A span on the default
/// extent may reach the end of time, so a formula shifting it must not
/// overflow, and its result is closed, an open span included. The leaves are
/// defined here.
///
/// - **`State`** is the stream's timeline, extent included, open span
///   included.
/// - **`Between`** reads two patterns, which may name one stream or two. The
///   formula is observed over the instants both streams are, starting
///   inactive, and points outside that extent are ignored. The points matching
///   either pattern are walked in time order, ties in the order they were
///   recorded, and when the streams differ the points of `start` come before
///   those of `end` at one instant. A point is read once: while inactive, a
///   match of `start` opens a span, and while active, a match of `end` closes
///   it there. A start while active and an end while inactive do nothing, so
///   the formula is total and a malformed stream is no error. A span that
///   would be empty, closed at its own start, lasts the one tick `[s, s + 1)`.
///   A span runs from its start to its end across a gap in the extent too, as
///   ending an open timeline does, known where the extent observed. A span
///   that no end closes is open, "ongoing", and read as a start on a timeline
///   is (see [open spans][open]): known active over the run of the extent
///   holding its start, and unknown after it, the later runs included, since
///   it may have ended in a gap. Over the extent of everything, the default,
///   it is known at its start only. So [`State`](Self::State) over a timeline
///   fed by starts and ends on the default extent, then given a bounded
///   extent with [`with_observed`](TimeIntervalSequence::with_observed), is
///   `Between` over the points that fed it, observed over the same extent.
///   Only then: a start forgets the runs of the extent after its own, so a
///   timeline fed over an extent with gaps set first, or narrowed afterwards
///   as a [`StreamSystem`](crate::StreamSystem) narrows its streams, differs
///   from `Between` after a later input: an end in a later run makes it read
///   the gap before the end as active and the runs after the end as unknown,
///   where `Between` reads them unknown and inactive. On the default extent
///   a timeline knows only what its inputs say, the gaps between a span and
///   the next start included, while `Between` reads the points as observed
///   everywhere.
/// - **`While`** holds the last sample: at `t` it is active when the last
///   point of the stream at or before `t`, within the same run of its extent,
///   matches, and where several points share an instant the last recorded
///   one is the sample. Before the first point of a run the value is unknown,
///   so the formula is observed from there to the end of the run. With a
///   `timeout`, a sample at `t` holds on `[t, min(next sample, t + timeout))`
///   and the formula is unknown from `t + timeout` to the next sample, or to
///   the end of the run: a sensor that went silent says nothing about what
///   follows, so the instants after it are neither active nor inactive.
/// - **`Occurs`** is observed wherever the stream is, and active on the
///   instant of each matching point: a point says nothing about the instants
///   between points.
///
/// The label of the timeline a formula evaluates to is the formula written
/// out.
///
/// # Open spans
///
/// A result is open when its state is ongoing because an input's is: an open
/// span means "active until an end that is not known yet", so the result is
/// open exactly when, reading every open input as active for good past its
/// extent, it is active for good, and it would not be without them. `Not`,
/// `And` and `Or` follow [`complement`], [`intersection`] and [`union`]:
///
/// - `And` is open when every part is open or known active to the end of time,
///   and at least one is open, from the latest instant they all hold from;
/// - `Or` is open when a part is open and none is known active to the end of
///   time, from the earliest instant a part was opened;
/// - `Not` is closed: where the input is open, its complement is inactive up
///   to the extent's end and unknown after, so nothing about it is ongoing.
///
/// A result is opened at the instant the list above gives, which may be later
/// than the instants its inputs were opened at. Closing it keeps what the
/// closed spans of its inputs give from that instant on; where that is not
/// one block from it, the result is closed, as an end would cut it off. So an
/// `Or` of an open `State` and a closed one with a span after the open instant,
/// apart from the open span, is closed: a state still active reads as ended.
/// `Between` is open when a start has no end, `Shift` closes its result, and
/// `While` and `Occurs`, which read points, are closed.
///
/// Openness is decided operation by operation, from what each operand says,
/// so formulas with the same spans and extent may differ in it. For one,
/// `a ∨ (a ∨ b)` may be open where `a ∨ b` is closed. The closed spans of `a`
/// after the instant `a ∨ b` opens at, not one block with it, close `a ∨ b`.
/// The outer `Or`, open from the later instant `a` was opened at, finds one
/// block from there in what the closed `a ∨ b` covers, and reads as one span
/// with the block before it. Compare such results with
/// [`covers_same`](TimeIntervalSequence::covers_same) and
/// [`observed`](TimeIntervalSequence::observed) rather than `==`, which
/// includes openness.
///
/// Do not end a derived timeline by hand. Closing it before its own open
/// instant is refused although its inputs accept that end, and
/// [`end_at`](TimeIntervalSequence::end_at) inside its extent makes the
/// instants after the end known inactive, where evaluating again from the
/// closed inputs says unknown. A [`StreamSystem`] never ends a derived stream:
/// ends go to the recorded streams it reads.
///
/// Closing the open inputs with [`end_at(t)`](TimeIntervalSequence::end_at)
/// then evaluating gives what evaluating then closing the result at `t` gives
/// when the inputs agree on where they stop speaking: every open input
/// observed with no gap from one common instant, before which every closed
/// span starts and after which every span was opened, to one common end, and
/// every closed input saying from that end on what it says to the end of
/// time. For an `And` or `Or` of `State`s, closed at or after the common end,
/// the timelines are equal; closed before it, inside the extents, the spans
/// are, and what is known may differ, since an end makes the instants after it
/// known inactive in the input and not always in the result. With `Not` over
/// some of the `State`s, closed at or after the common end, the spans are
/// still the same, but the closed result does not know what closing an input
/// tells: that its complement is inactive from the common end to `t`. Under
/// nested negations, as in `¬¬a`, even the spans differ: the complement of a
/// complement is closed where `a` is open.
///
/// # Step values
///
/// A value that holds until it changes (an occupancy, a counter) needs no
/// sequence shape of its own: it is a point sequence of its changes, read with
/// sample and hold, which is what `While` does, so "count above five" is
/// `while_matching`. [`while_within`](Formula::while_within) adds a timeout for
/// a sensor that may go silent: its last sample stops holding after that many
/// ticks and what follows is unknown, not a value. [`Events::Changes`] is the
/// canonical form of a step, the points with each repeat dropped, for a host
/// that stores or streams only the changes.
///
/// ```
/// use chronoloom::stream_system::StreamSystem;
/// use chronoloom::{Condition, Formula, Pattern, Processor};
/// use chronoloom::{TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream("count", TimePointSequence::from_events("count", vec![
///     TimePointEvent::new(0, 2_i64),
///     TimePointEvent::new(10, 9),
///     TimePointEvent::new(100, 1),
/// ]))?;
///
/// // Busy while the last count is above five, for at most 30 ticks after it.
/// let busy = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 30);
/// let busy = Processor::new("busy", "busy", busy).evaluate(&room)?;
/// let busy = busy.as_time_interval().unwrap();
///
/// assert_eq!(busy[0].bounds(), (10, 40));
/// // Past the timeout the sensor was silent: unknown, not inactive.
/// assert!(!busy.contains(50) && !busy.is_observed(50));
/// assert!(busy.is_observed(100));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Normal form
///
/// [`conjunctive_normal_form`] rewrites a formula as an `And` of `Or`s of
/// literals, a literal being a leaf, a `Shift` or their `Not`, which denotes
/// the same spans and extent; whether it is open may differ, since openness
/// is decided operation by operation (see open spans above). It pushes every
/// `Not` inward and distributes `Or` over `And`, which three-valued logic
/// allows because it is Kleene's: its "and" and "or" are distributive and
/// `¬(a ∧ b)` is `¬a ∨ ¬b`.
/// A `Shift` is an atom, since a complement does not commute with it, but the
/// formula inside it is normalized too. This is one more way to write a state,
/// not a separate mechanism.
///
/// ```
/// use chronoloom::{Condition, Formula, Pattern};
///
/// let hot = Formula::while_matching(Pattern::new("temperature", Condition::Greater(30.0_f64)));
/// let humid = Formula::while_matching(Pattern::new("humidity", Condition::Greater(80.0_f64)));
/// let stuffy = !hot.clone().and(humid.clone());
///
/// assert_eq!(stuffy.to_string(), "¬(while(temperature > 30.0) ∧ while(humidity > 80.0))");
/// assert_eq!(
///     stuffy.conjunctive_normal_form().to_string(),
///     "(¬while(temperature > 30.0) ∨ ¬while(humidity > 80.0))",
/// );
/// ```
///
/// [`Condition::Within`]: super::Condition::Within
/// [`Events::Changes`]: super::Events::Changes
/// [`complement`]: TimeIntervalSequence::complement
/// [`conjunctive_normal_form`]: Formula::conjunctive_normal_form
/// [`intersection`]: TimeIntervalSequence::intersection
/// [open]: TimeIntervalSequence#an-open-last-span
/// [`transform`]: TimeIntervalSequence::transform
/// [`union`]: TimeIntervalSequence::union
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Formula {
    /// A timeline stream, as it is.
    State(StreamId),
    /// Active from a point matching `start` until the next one matching `end`.
    Between {
        /// The points that open a span.
        start: Pattern,
        /// The points that close it.
        end: Pattern,
    },
    /// Active while the last sample of the pattern's stream matches, and for
    /// at most `timeout` ticks after it if there is a timeout.
    While {
        /// The points that are samples.
        pattern: Pattern,
        /// How long a sample holds, if it does: unknown after that.
        #[cfg_attr(
            feature = "serde",
            serde(default, deserialize_with = "crate::serialisation::positive_timeout")
        )]
        timeout: Option<Timestamp>,
    },
    /// Active on the instant of each matching point.
    Occurs(Pattern),
    /// The observed instants where the formula is not active.
    Not(Box<Formula>),
    /// Active where every formula is.
    And(Vec<Formula>),
    /// Active where at least one formula is.
    Or(Vec<Formula>),
    /// The formula with every span `[s, e)` moved to `[s + alpha, e + beta)`.
    Shift {
        /// The formula to shift.
        formula: Box<Formula>,
        /// The shift of every lower bound.
        alpha: Timestamp,
        /// The shift of every upper bound.
        beta: Timestamp,
    },
}

impl Formula {
    /// Every stream the formula reads, with repeats, in the order the tree is
    /// walked.
    pub(super) fn read_streams<'a>(&'a self, streams: &mut Vec<&'a StreamId>) {
        match self {
            Self::State(stream) => streams.push(stream),
            Self::Between { start, end } => streams.extend([&start.stream, &end.stream]),
            Self::While { pattern, .. } | Self::Occurs(pattern) => streams.push(&pattern.stream),
            Self::Not(inner) => inner.read_streams(streams),
            Self::And(formulas) | Self::Or(formulas) => {
                for formula in formulas {
                    formula.read_streams(streams);
                }
            }
            Self::Shift { formula, .. } => formula.read_streams(streams),
        }
    }

    /// The timeline `stream`, as it is.
    #[must_use]
    pub fn state(stream: impl Into<StreamId>) -> Self {
        Self::State(stream.into())
    }

    /// Active from a point matching `start` until the next one matching `end`,
    /// with a span that no end closes open.
    #[must_use]
    pub const fn between(start: Pattern, end: Pattern) -> Self {
        Self::Between { start, end }
    }

    /// Active while the last sample of the pattern's stream matches.
    #[must_use]
    pub const fn while_matching(pattern: Pattern) -> Self {
        Self::While {
            pattern,
            timeout: None,
        }
    }

    /// [`while_matching`](Formula::while_matching) where a sample stops holding
    /// `timeout` ticks after it was taken, and what follows, until the next
    /// sample, is unknown.
    ///
    /// # Panics
    ///
    /// If `timeout` is not positive: a sample that holds no time is no sample.
    /// Like [`hold`](Formula::hold), the argument is a programming error rather
    /// than data, so it is not a `Result`.
    #[must_use]
    pub fn while_within(pattern: Pattern, timeout: Timestamp) -> Self {
        assert!(
            timeout > 0,
            "a sample holds at least one tick, got {timeout}"
        );
        Self::While {
            pattern,
            timeout: Some(timeout),
        }
    }

    /// Active on the instant of each point the pattern matches.
    #[must_use]
    pub const fn occurs(pattern: Pattern) -> Self {
        Self::Occurs(pattern)
    }

    /// Active for `ticks` ticks from each point the pattern matches: a point at
    /// `t` makes `[t, t + ticks)` active, and holds that overlap or touch merge.
    ///
    /// This is `Shift { Occurs(pattern), 0, ticks - 1 }` and no variant of its
    /// own, so it is three-valued like any shift: an instant is known when it
    /// is active, or when the `ticks` instants up to it were all observed.
    /// `hold(pattern, 1)` is `Occurs`.
    /// A hold that would reach past the last timestamp saturates there.
    ///
    /// # Panics
    ///
    /// If `ticks` is not positive: a hold of no duration is no span, and a
    /// negative one would be a shift back in time, which [`shift`](Formula::shift)
    /// says better. Like the range of a point sequence, the argument is a
    /// programming error rather than data, so it is not a `Result`.
    #[must_use]
    pub fn hold(pattern: Pattern, ticks: Timestamp) -> Self {
        assert!(ticks > 0, "a hold lasts at least one tick, got {ticks}");
        Self::occurs(pattern).shift(0, ticks - 1)
    }

    /// Active where both this and `other` are. Chains read flat: `a.and(b)
    /// .and(c)` is one `And` of three.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match self {
            Self::And(mut formulas) => {
                formulas.push(other);
                Self::And(formulas)
            }
            formula => Self::And(vec![formula, other]),
        }
    }

    /// Active where either this or `other` is. Chains read flat: `a.or(b)
    /// .or(c)` is one `Or` of three.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match self {
            Self::Or(mut formulas) => {
                formulas.push(other);
                Self::Or(formulas)
            }
            formula => Self::Or(vec![formula, other]),
        }
    }

    /// This formula with every span `[s, e)` moved to `[s + alpha, e + beta)`.
    #[must_use]
    pub fn shift(self, alpha: Timestamp, beta: Timestamp) -> Self {
        Self::Shift {
            formula: Box::new(self),
            alpha,
            beta,
        }
    }

    /// An `And` of `Or`s of literals that denotes the same spans and extent as
    /// this formula; whether it is open may differ.
    ///
    /// A literal is a leaf (`State`, `Between`, `While`, `Occurs`) or a
    /// `Shift`, plain or under one `Not`. The result is always an `And`, of one
    /// `Or` per clause, even for a single literal, so its shape can be relied
    /// on; a clause or literal that repeats is kept once.
    #[must_use]
    pub fn conjunctive_normal_form(&self) -> Self {
        let mut clauses: Vec<Vec<Self>> = Vec::new();
        for clause in negation_normal_form(self, false).clauses() {
            if !clauses.contains(&clause) {
                clauses.push(clause);
            }
        }

        Self::And(clauses.into_iter().map(Self::Or).collect())
    }
}

impl Not for Formula {
    type Output = Self;

    /// The observed instants where the formula is not active.
    fn not(self) -> Self {
        Self::Not(Box::new(self))
    }
}

/// A formula with every `Not` pushed down to a literal.
enum Normal {
    Literal(Formula),
    And(Vec<Normal>),
    Or(Vec<Normal>),
}

/// `formula`, or its negation, with every `Not` pushed down to a literal.
fn negation_normal_form(formula: &Formula, negated: bool) -> Normal {
    let all = |formulas: &[Formula]| {
        formulas
            .iter()
            .map(|formula| negation_normal_form(formula, negated))
            .collect()
    };

    match formula {
        Formula::Not(inner) => negation_normal_form(inner, !negated),
        Formula::And(formulas) if negated => Normal::Or(all(formulas)),
        Formula::And(formulas) => Normal::And(all(formulas)),
        Formula::Or(formulas) if negated => Normal::And(all(formulas)),
        Formula::Or(formulas) => Normal::Or(all(formulas)),
        atom => {
            let atom = match atom {
                // Inside a shift the formula is a timeline of its own, which
                // can be normalized without touching the shift.
                Formula::Shift {
                    formula,
                    alpha,
                    beta,
                } => Formula::Shift {
                    formula: Box::new(formula.conjunctive_normal_form()),
                    alpha: *alpha,
                    beta: *beta,
                },
                other => other.clone(),
            };
            Normal::Literal(if negated { !atom } else { atom })
        }
    }
}

impl Normal {
    /// The clauses of the conjunctive normal form: a conjunction of
    /// disjunctions of literals, written as lists.
    fn clauses(self) -> Vec<Vec<Formula>> {
        match self {
            Self::Literal(literal) => vec![vec![literal]],
            Self::And(parts) => parts.into_iter().flat_map(Self::clauses).collect(),
            Self::Or(parts) => {
                // One empty clause, which is false, and each part either
                // extends every clause or, if it is true, absorbs them all.
                let mut product: Vec<Vec<Formula>> = vec![Vec::new()];
                for part in parts {
                    let alternatives = part.clauses();
                    let mut next = Vec::with_capacity(product.len() * alternatives.len());
                    for clause in &product {
                        for alternative in &alternatives {
                            let mut joined = clause.clone();
                            for literal in alternative {
                                if !joined.contains(literal) {
                                    joined.push(literal.clone());
                                }
                            }
                            next.push(joined);
                        }
                    }
                    product = next;
                }
                product
            }
        }
    }
}

impl fmt::Display for Formula {
    /// The formula in the notation of the documentation, with parentheses where
    /// leaving them out would change what it means.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(stream) => write!(f, "{stream}"),
            Self::Between { start, end } => write!(f, "between({start}, {end})"),
            Self::While {
                pattern,
                timeout: None,
            } => write!(f, "while({pattern})"),
            Self::While {
                pattern,
                timeout: Some(timeout),
            } => write!(f, "while({pattern}, within {timeout})"),
            Self::Occurs(pattern) => write!(f, "occurs({pattern})"),
            Self::Not(formula) => {
                f.write_str("¬")?;
                write_operand(formula, matches!(**formula, Self::And(_) | Self::Or(_)), f)
            }
            Self::And(formulas) => write_all(formulas, "∧", "⊤", f),
            Self::Or(formulas) => write_all(formulas, "∨", "⊥", f),
            Self::Shift {
                formula,
                alpha,
                beta,
            } => {
                write_operand(
                    formula,
                    matches!(**formula, Self::And(_) | Self::Or(_) | Self::Not(_)),
                    f,
                )?;
                write!(f, "[{alpha}, {beta}]")
            }
        }
    }
}

/// Write `formula`, in parentheses when `grouped`.
fn write_operand(formula: &Formula, grouped: bool, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if grouped {
        write!(f, "({formula})")
    } else {
        write!(f, "{formula}")
    }
}

/// Write `formulas` joined by `symbol`, or `empty` when there are none.
fn write_all(
    formulas: &[Formula],
    symbol: &str,
    empty: &str,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    if formulas.is_empty() {
        return f.write_str(empty);
    }

    for (index, formula) in formulas.iter().enumerate() {
        if index > 0 {
            write!(f, " {symbol} ")?;
        }
        write_operand(
            formula,
            matches!(formula, Formula::And(_) | Formula::Or(_)),
            f,
        )?;
    }

    Ok(())
}
