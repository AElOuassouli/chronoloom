//! Set algebra over time points and intervals.
//!
//! `chronoloom` is a small library, with no dependencies unless the optional
//! `serde` feature is on, for reasoning about temporal data: instants,
//! half-open intervals, the operations that combine them, and processors that
//! derive timelines from events over a recording held whole. This page names
//! the types; the [guide](https://aelouassouli.github.io/chronoloom/guide/) on
//! the [project site](https://aelouassouli.github.io/chronoloom/) walks through
//! primitives, sequences and stream systems with examples, after its Concepts
//! pages, and the full guide, processors and saving included, is in the
//! [repository](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/guide/).
//!
//! The library is three layers, each usable alone and each built on the one
//! beneath it: primitives (events and values), sequences, and stream systems.
//!
//! # Primitives
//!
//! Two event shapes make up the vocabulary, both generic over the value they
//! carry — a measurement, a label, a set of tags, or nothing at all:
//!
//! - [`TimePointEvent`] anchors a value to a single instant, with no duration.
//! - [`TimeIntervalEvent`] attaches a value to a span of time.
//!
//! ```
//! use chronoloom::{TimeIntervalEvent, TimePointEvent};
//!
//! let reading = TimePointEvent::new(1_700_000_000, 21.5_f64);
//! let phase = TimeIntervalEvent::new(0, 60, "warm-up")?;
//!
//! assert_eq!(reading.timestamp(), 1_700_000_000);
//! assert_eq!(phase.duration(), 60);
//! # Ok::<(), chronoloom::IntervalError>(())
//! ```
//!
//! Where the value type is known at run time only, [`Value`] carries a value of
//! any [`DType`], and [`Event`] an event of either shape, an interval possibly
//! not closed yet. [`Temporal`] reads where any event starts and ends.
//!
//! # Sequences
//!
//! [`TimePointSequence`] collects point events and keeps them in time order
//! however they arrive. Events sit contiguously, sorted by timestamp, so
//! lookups and windows binary-search that order rather than scanning, and a
//! window comes back as a real slice.
//!
//! ```
//! use chronoloom::{TimePointEvent, TimePointSequence};
//!
//! let readings = TimePointSequence::from_events("readings", vec![
//!     TimePointEvent::new(30, 3.0),
//!     TimePointEvent::new(10, 1.0),
//!     TimePointEvent::new(20, 2.0),
//! ]);
//!
//! let window: Vec<i64> = readings.range(10..30).iter().map(|e| e.timestamp()).collect();
//! assert_eq!(window, [10, 20]);
//!
//! assert_eq!(readings.nearest(28).map(|e| e.timestamp()), Some(30));
//! ```
//!
//! [`TimeIntervalSequence`] is the other shape: one state over time, as the
//! spans during which it was active. Overlapping and touching spans merge as
//! they arrive, so the timeline stays a canonical, disjoint description of which
//! instants are covered, however it was built.
//!
//! ```
//! use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};
//!
//! let mut uptime = TimeIntervalSequence::new("uptime");
//! uptime.insert(TimeIntervalEvent::span(0, 5)?)?;
//! uptime.insert(TimeIntervalEvent::span(20, 30)?)?;
//! uptime.insert(TimeIntervalEvent::span(5, 25)?)?;
//!
//! // The last span bridged the gap, so all three are one.
//! assert_eq!(uptime.len(), 1);
//! assert!(uptime.contains(12));
//! # Ok::<(), chronoloom::IntervalError>(())
//! ```
//!
//! Every sequence has a label, its identity, and may name its [`Unit`]. A
//! [`Sequence`] holds a sequence of either shape and any point value type, and
//! records [`Event`]s into it all or nothing, refusing with a
//! [`SequenceError`].
//!
//! # What was observed
//!
//! Every sequence carries an [`ObservationTime`], `T_obs = [t_start, t_end)`,
//! the instants it was observed over. An instant inside it with no span is
//! inactive; outside it, nothing is known. A new sequence is observed over no
//! instant, and its observation time grows from its data, to the smallest
//! span holding every event recorded. Operations keep a result wherever it can
//! be decided, and
//! [`TimeIntervalSequence::complement`] is the observed instants that are not
//! active. In a stream system, every stream shares the system's observation
//! time, when the system was recording.
//!
//! # Stream systems
//!
//! A [`StreamSystem`] is a [`DatasetMode`], an observation time and the
//! streams of a subject, each a [`Sequence`] held under its label. A stream is a timeline or points of one
//! [`PointValue`] type (`bool`, `i64`, `f64` or `String`), whose [`DType`]
//! names it as data. Live mode is a placeholder for now, behaving exactly as
//! batch mode. [`StreamSystem::record_batch`] records into the streams by
//! label, all or nothing across them, refusing with a [`RecordError`]. A
//! recorded stream is never rewritten: cleaning one is evaluating a processor
//! and inserting its output as a new stream. The system's observation time,
//! when it was recording, is every stream's: recording and inserting grow it,
//! [`StreamSystem::set_observation_time`] widens it, and, as a dataset,
//! [`StreamSystem::observe`] and [`StreamSystem::slice`] narrow it and every
//! stream to an observation time or a window of time at once.
//!
//! # Processors
//!
//! A [`Formula`] describes a state as data: active between one kind of event
//! and the next, held for a duration after an event, or wherever other states
//! are. A [`Processor`] is one recipe: its
//! id, the inputs it reads, a formula over them, and the one output it
//! produces; it is how point sequences become timelines, and timelines become
//! new ones. [`Processor::evaluate`] runs one over the data a [`StreamSystem`]
//! holds. [`Processor::with_input`] declares what a processor expects of its
//! inputs, and [`Processor::validate`] lists every problem without a system.
//!
//! # Expressions
//!
//! The [`expression`] module describes timelines as data: an
//! [`Expression`](expression::Expression) is a tree of operators (`¬`, `∧`,
//! `∨`, `shift`, `transform`) over named leaves, a pattern that can be kept,
//! written out in a stable notation (`transform(a ∧ ¬b, 2, 5)`) and checked
//! against the [`Shape`](expression::Shape) of each name. One
//! [`Expression::evaluate`](expression::Expression::evaluate) evaluates it
//! over events, each name bound to a list of intervals or points
//! ([`EventBindings`](expression::EventBindings)), or over sequences, each
//! name the label of one ([`SequenceBindings`](expression::SequenceBindings),
//! and [`StreamSystem::evaluate`] over a system's streams), with the same
//! intervals or points from both. Its operators are two-valued and ignore the
//! observation time. A [`Graph`](expression::Graph) evaluates several
//! expressions at once.
//!
//! # Saving and loading
//!
//! With the `serde` feature, sequences, systems and processors are saved and
//! loaded with any self-describing format, as documents that start with a format version and
//! are validated when read, so a document that loads is always a valid value.
//! The `serialisation` module (present with the feature) documents the format,
//! and with the `json-schema` feature it also gives the JSON Schema of a
//! processor.
//!
//! # Intervals are half-open
//!
//! An interval spans `[start, end)` — `start` is included, `end` is excluded.
//! Two intervals that merely touch (`[0, 5)` and `[5, 9)`) therefore share no
//! instant, and so do not intersect. A span is also never empty: `end` must be
//! strictly after `start`.
//!
//! ```
//! use chronoloom::TimeIntervalEvent;
//!
//! let a = TimeIntervalEvent::new(0, 5, "a")?;
//! let b = TimeIntervalEvent::new(5, 9, "b")?;
//!
//! assert_eq!(a.intersection(&b), None);
//! # Ok::<(), chronoloom::IntervalError>(())
//! ```
//!
//! Union takes the opposite view of the same fact: those two intervals together
//! cover exactly `[0, 9)` with no instant missing, so they merge.
//!
//! ```
//! use chronoloom::TimeIntervalEvent;
//!
//! let a = TimeIntervalEvent::new(0, 5, "a")?;
//! let b = TimeIntervalEvent::new(5, 9, "b")?;
//!
//! assert_eq!(a.union(&b), vec![TimeIntervalEvent::span(0, 9)?]);
//! # Ok::<(), chronoloom::IntervalError>(())
//! ```
//!
//! Python bindings are published separately as [`chronoloompy`] on PyPI.
//!
//! [`chronoloompy`]: https://pypi.org/project/chronoloompy/

#![warn(missing_docs)]

/// Compiles and runs the README's examples under `cargo test`, so its code
/// cannot drift away from the API it documents. Exists only during doctest
/// collection, and never appears in the rendered documentation.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

// The guide's chapters, compiled and run the same way, one struct per chapter.
// The project site displays those its nav lists, without their hidden lines.

/// Runs the examples of the guide's introduction.
#[cfg(doctest)]
#[doc = include_str!("../guide/index.md")]
struct GuideIntroduction;

/// Runs the examples of the guide's chapter on primitives.
#[cfg(doctest)]
#[doc = include_str!("../guide/primitives.md")]
struct GuidePrimitives;

/// Runs the examples of the guide's chapter on sequences.
#[cfg(doctest)]
#[doc = include_str!("../guide/sequences.md")]
struct GuideSequences;

/// Runs the examples of the guide's chapter on set algebra.
#[cfg(doctest)]
#[doc = include_str!("../guide/set-algebra.md")]
struct GuideSetAlgebra;

/// Runs the examples of the guide's chapter on moving a timeline in time.
#[cfg(doctest)]
#[doc = include_str!("../guide/moving-in-time.md")]
struct GuideMovingInTime;

/// Runs the examples of the guide's chapter on what was observed.
#[cfg(doctest)]
#[doc = include_str!("../guide/what-was-observed.md")]
struct GuideWhatWasObserved;

/// Runs the examples of the guide's chapter on open spans.
#[cfg(doctest)]
#[doc = include_str!("../guide/open-spans.md")]
struct GuideOpenSpans;

/// Runs the examples of the guide's chapter on recording events.
#[cfg(doctest)]
#[doc = include_str!("../guide/recording-events.md")]
struct GuideRecordingEvents;

/// Runs the examples of the guide's chapter on stream systems.
#[cfg(doctest)]
#[doc = include_str!("../guide/stream-systems.md")]
struct GuideStreamSystems;

/// Runs the examples of the guide's chapter on expressions.
#[cfg(doctest)]
#[doc = include_str!("../guide/expressions.md")]
struct GuideExpressions;

/// Runs the examples of the guide's chapter on processors.
#[cfg(doctest)]
#[doc = include_str!("../guide/processors.md")]
struct GuideProcessors;

/// Runs the examples of the guide's chapter on cleaning a stream.
#[cfg(doctest)]
#[doc = include_str!("../guide/cleaning-a-stream.md")]
struct GuideCleaningAStream;

/// Compiles the guide's chapter on saving and loading. Its examples need the
/// `serde` feature, so they are ignored here and run as doctests of the
/// `serialisation` module.
#[cfg(doctest)]
#[doc = include_str!("../guide/saving-and-loading.md")]
struct GuideSavingAndLoading;

/// Checks the guide's chapter on what is not here yet, which has no examples.
#[cfg(doctest)]
#[doc = include_str!("../guide/not-here-yet.md")]
struct GuideNotHereYet;

pub mod expression;
mod operator;
pub mod primitives;
pub mod processing;
pub mod processor;
pub mod sequences;
#[cfg(feature = "serde")]
pub mod serialisation;
pub mod stream_system;

pub use primitives::{
    DType, Event, IntervalError, Temporal, TimeIntervalEvent, TimePointEvent, Timestamp, Value,
    ValueTypeError,
};
pub use processing::{Condition, Events, Formula, Input, Pattern, ProcessError, Recipe};
pub use processor::{Processor, ProcessorId};
pub use sequences::{
    ObservationTime, SequenceError, TimeIntervalSequence, TimePointSequence, Unit,
};
pub use stream_system::{DatasetMode, PointValue, RecordError, Sequence, StreamSystem};
