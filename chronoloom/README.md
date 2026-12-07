# chronoloom

Set algebra over time points and intervals, in a small Rust library with no
dependencies unless you ask for the optional `serde` feature. Events become
timelines, timelines combine with set operations, and formulas run over a
recording held whole.

The library is three layers, each usable on its own and each built on the one
beneath it:

- **Primitives**: events at an instant or over a span, and values of a few
  basic types. Two intervals intersect or unite with no sequence around them.
- **Sequences**: a point sequence or a timeline, under a label, with the
  instants it was observed over, so that "inactive" and "unknown" differ.
  Timelines combine with set operations, and a sequence records events all or
  nothing.
- **Stream systems**: a `StreamSystem` holds sequences under their labels as
  one dataset, and records events into them by label.

Over a stream system, a `Processor` is a formula that turns points into
timelines and timelines into new ones. Behind features, systems and processors
save and load, and a processor has a JSON Schema.

Intervals are **half-open**: `start` is included, `end` is excluded. Two
intervals that merely touch (`[0, 5)` and `[5, 9)`) therefore share no instant.

The document follows the layers: primitives; sequences, moving a timeline in
time, what was observed, open spans and recording events; stream systems and
their modes; then the processors evaluated over a system, cleaning a stream,
and saving and loading.

The [project site](https://aelouassouli.github.io/chronoloom/) states the
model in short definitions (time, events, timelines, the observed extent and
the three-valued algebra), draws the `overview` example as a figure, and hosts
the API reference of the latest release. The example runs with
`cargo run --example overview`: a system of two point sequences and two
timelines recorded in one batch, then the instants the room ran with its door
shut, read as active, inactive and unknown.

## Primitives

Two event shapes make up the vocabulary, both generic over the value they carry
— a measurement, a label, a set of tags, or nothing at all (`()`):

- `TimePointEvent` anchors a value to a single instant, with no duration.
- `TimeIntervalEvent` attaches a value to a span of time. Construction is
  validated, so `end` is always strictly after `start` and a span is never
  empty.

Instants are `Timestamp`s, an `i64` count of ticks in a unit `chronoloom` never
interprets: it compares, shifts and subtracts them, and negative values are
ordinary.

```rust
use chronoloom::{TimeIntervalEvent, TimePointEvent};

let reading = TimePointEvent::new(1_700_000_000, 21.5_f64);
assert_eq!(reading.timestamp(), 1_700_000_000);

let phase = TimeIntervalEvent::new(0, 60, "warm-up").unwrap();
assert_eq!(phase.duration(), 60);

assert!(TimeIntervalEvent::span(5, 5).is_err());
```

### Operations on a pair of intervals

Two `TimeIntervalEvent`s can be intersected — the span where both are active —
or united — the spans covered by either, merged when nothing separates them.

```rust
use chronoloom::TimeIntervalEvent;

let a = TimeIntervalEvent::new(0, 5, "a").unwrap();
let b = TimeIntervalEvent::new(5, 9, "b").unwrap();

// Half-open, so touching intervals share no instant.
assert_eq!(a.intersection(&b), None);

// But together they cover exactly [0, 9), so they merge.
assert_eq!(a.union(&b), vec![TimeIntervalEvent::span(0, 9).unwrap()]);

// A real gap keeps them apart, always ordered by start.
let far = TimeIntervalEvent::new(20, 30, "c").unwrap();
assert_eq!(a.union(&far).len(), 2);
```

Both work on the time dimension only: they accept intervals carrying different
kinds of value, consume neither, and return valueless spans. Reattach a value
with `map` if the result needs to mean something.

### Values and events of any type

The event types are generic over their value, which suits code that knows the
type. Where the type is known at run time only, as with the events of many
streams travelling together, three types carry it as data:

- `DType` names a value type: `Bool`, `Integer`, `Float` or `Text`, for `bool`,
  `i64`, `f64` and `String`, the types a point sequence of a stream system
  carries. It is `#[non_exhaustive]`, so a `match` on it needs a wildcard arm.
- `Value` is a value of any of them. It converts with the standard traits:
  `From` a `bool`, `i64`, `f64`, `String` or `&str`, and `TryFrom` back,
  failing with a `ValueTypeError` that names both dtypes.
- `Event` is an event of either shape: `Point(TimePointEvent<Value>)`, or
  `Interval { start, end }`, whose `end` is `None` while the interval is not
  closed yet. It is plain data and checks nothing: the sequence that records it
  does (see Recording events).

The `Temporal` trait reads where any event starts and ends, a point at its
instant and an interval not closed yet with no end, so generic code takes
events of either shape.

```rust
use chronoloom::{DType, Event, Temporal, TimePointEvent, Value};

let reading = Value::from(21.5);
assert_eq!(reading.dtype(), DType::Float);
assert_eq!(f64::try_from(reading.clone()), Ok(21.5));
assert!(i64::try_from(reading.clone()).is_err());

let point = Event::Point(TimePointEvent::new(10, reading));
let open = Event::Interval { start: 3, end: None };
assert_eq!((point.start(), point.end()), (10, Some(10)));
assert_eq!((open.start(), open.end()), (3, None));
```

## Sequences

`TimePointSequence` collects point events and keeps them in time order however
they arrive. Events sit contiguously in one `Vec`, sorted by timestamp, so
lookups and windows binary-search that maintained order rather than scanning,
and a window comes back as a real slice. Adding an event that belongs at the
end — the usual case for events arriving in time order — costs no shifting at
all. Several events may share an instant, where they keep the order they were
added.

```rust
use chronoloom::{TimePointEvent, TimePointSequence};

let readings = TimePointSequence::from_events("readings", vec![
    TimePointEvent::new(30, 3.0),
    TimePointEvent::new(10, 1.0),
    TimePointEvent::new(20, 2.0),
]);

// Ordered however the events arrived.
let seen: Vec<i64> = readings.iter().map(|e| e.timestamp()).collect();
assert_eq!(seen, [10, 20, 30]);

// Any Rust range works, and a window is a slice of the sequence itself.
let window: &[TimePointEvent<f64>] = readings.range(10..30);
assert_eq!(window.len(), 2);

// The closest event in either direction, when the exact instant is missing.
assert_eq!(readings.nearest(28).map(|e| e.timestamp()), Some(30));
```

`before` and `after` answer the same question one-sidedly, and both bounds are
inclusive — an event landing exactly on the instant is the answer.

Every sequence carries a `label`, the first argument of its constructors: a
plain string that says what it records and is its identity. `set_label`
replaces it. A sequence may also name a `Unit`, `Seconds` or `Milliseconds`:
the unit its values are in for a point sequence, a statement the caller
attaches for a timeline, which holds no values. It has none at first, and
`unit` and `set_unit` read and replace it. A unit is a statement about the
data, never the unit of the instants: nothing converts between units.

`TimeIntervalSequence` is the other shape: **one state over time**, as the spans
during which it was active. Every span means the same thing, so there is no
per-span value. Overlapping and touching spans merge as they arrive, keeping the
timeline a canonical, disjoint description of which instants are covered.

```rust
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

let mut uptime = TimeIntervalSequence::new("uptime");
uptime.insert(TimeIntervalEvent::span(0, 5).unwrap()).unwrap();
uptime.insert(TimeIntervalEvent::span(20, 30).unwrap()).unwrap();

// Touching [0, 5) leaves no instant between them, so they merge.
uptime.insert(TimeIntervalEvent::span(5, 9).unwrap()).unwrap();
assert_eq!(uptime[0].bounds(), (0, 9));

// A span reaching across the gap swallows both.
uptime.insert(TimeIntervalEvent::span(7, 25).unwrap()).unwrap();
assert_eq!(uptime.len(), 1);
assert!(uptime.contains(12));
```

Because the timeline is normalized, `len` counts the spans left after merging —
not the number inserted — and two timelines are equal exactly when they have
the same label and unit, cover the same instants over the same observed extent
(see What was observed) and are open in the same way (see Open spans), however
they were built. `covers_same` asks about the coverage alone, for timelines
labelled differently.

Two timelines combine with the usual set algebra. Both operands are borrowed and
left untouched; each operation returns a new sequence. Since both are already
ordered, each is a single pass over the two — linear, with no sorting.

```rust
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

let up = TimeIntervalSequence::from_spans("up", vec![
    TimeIntervalEvent::span(0, 100).unwrap(),
]);
let maintenance = TimeIntervalSequence::from_spans("maintenance", vec![
    TimeIntervalEvent::span(10, 20).unwrap(),
    TimeIntervalEvent::span(30, 40).unwrap(),
]);

// Up, but not in maintenance.
let serving = up.difference(&maintenance);
let bounds: Vec<(i64, i64)> = serving.iter().map(|s| s.bounds()).collect();
assert_eq!(bounds, [(0, 10), (20, 30), (40, 100)]);

// Everything in maintenance happened while up — the same instants, under a
// description the operation derived.
let shared = up.intersection(&maintenance);
assert!(shared.covers_same(&maintenance));
assert_eq!(shared.label(), "up ∩ maintenance");

// Both operands are untouched and still usable.
assert!(up.union(&maintenance).covers_same(&up));
```

`symmetric_difference` is the XOR: the instants covered by exactly one of the
two timelines.

A set operation, `complement` and `transform` label their result out of their
operands' labels, as `up ∩ maintenance` above: `A ∪ B`, `A ∩ B`, `A \ B`,
`A △ B`, `¬A` and `A[alpha, beta]`. An operand is written in parentheses when
its label holds a space outside parentheses and square brackets, or when its
brackets are unbalanced, and a transformed complement is written `(¬A)[1, 2]`.
A set operation keeps the unit when both operands have the same one, and gives
none otherwise.

## Moving a timeline in time

`transform` shifts each bound of every span independently: `alpha` moves the
lower bound, `beta` the upper, so `A[alpha, beta]` turns every span `[s, e)`
into `[s + alpha, e + beta)`. Widening a timeline asks "was this active *near*
here"; narrowing it asks "was this active for a solid stretch". Spans that meet
after widening are merged, and spans narrowed away to nothing disappear.

```rust
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

let alerts = TimeIntervalSequence::from_spans("alerts", vec![
    TimeIntervalEvent::span(0, 10).unwrap(),
    TimeIntervalEvent::span(14, 20).unwrap(),
]);

// Two ticks of slack on each side close the four-tick gap exactly.
let within_two = alerts.transform(-2, 2).unwrap();
let bounds: Vec<(i64, i64)> = within_two.iter().map(|s| s.bounds()).collect();
assert_eq!(bounds, [(-2, 22)]);

// Only stretches longer than six ticks have anything left after six ticks of
// lead-in, and the six-tick alert is gone entirely.
let sustained = alerts.transform(6, 0).unwrap();
let bounds: Vec<(i64, i64)> = sustained.iter().map(|s| s.bounds()).collect();
assert_eq!(bounds, [(6, 10)]);
```

Only the difference `alpha - beta` decides what happens structurally, so a call
either narrows spans and widens gaps, or the reverse — it can drop spans or
merge them, never both. It is a single pass, and the one operation that can fail:
a shift that pushes a bound outside the timestamp range returns
`IntervalError::BoundOverflow`.

The result's observed extent (see What was observed) holds every instant whose
answer the timeline decides. Its value at `t` reads the closed window from
`t - max(alpha, beta)` to `t - min(alpha, beta)`: widening is known where the
window holds an active instant or lies wholly inside the extent, and narrowing
where the window is wholly active or holds an instant known inactive.

## What was observed

A timeline with no span after `t` reads as "inactive after `t`", whether the
data stopped, the sensor was offline, or it has not arrived yet. Every sequence
therefore carries an `Extent`, the instants it was observed over, which starts
as everything. Inside it, no span means inactive; outside it, nothing is known.
`contains` keeps asking whether an instant is active, and `is_observed` tells
inactive from unknown.

Operations keep a result wherever it can be decided: a union is active where
either side is known active, even where the other was not observed. `complement`
is the observed instants that are not active, `¬A`.

```rust
use chronoloom::{Extent, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let seen = |start, end| Extent::from_spans(vec![span(start, end)]);

// Observed over [0, 10) only: what happens after that is unknown.
let up = TimeIntervalSequence::from_spans("up", vec![span(2, 5)])
    .with_observed(seen(0, 10));
assert!(!up.contains(7) && up.is_observed(7));
assert!(!up.contains(20) && !up.is_observed(20));

let down = up.complement();
assert!(down.contains(7) && !down.contains(3));

// Another sensor watched [20, 30) and saw activity there. The union is active
// there, and unknown in the gap between the two.
let other = TimeIntervalSequence::from_spans("other", vec![span(22, 25)])
    .with_observed(seen(20, 30));
let either = up.union(&other);
assert!(either.contains(23) && !either.is_observed(15));

// An event outside the extent grows it, since it proves the instant was seen.
let mut up = up;
up.insert(span(40, 45)).unwrap();
assert!(up.is_observed(42));
```

`with_observed` sets the extent and cuts the data to it, and
`StreamSystem::observe` narrows every member at once. Equality includes the
extent; `covers_same` does not.

## Open spans

A timeline can also be fed as things happen: `start_at(t)` opens a new last
span at `t`, and `end_at(t)` closes it. Starts and ends arrive in time order: a
start is refused while a span is open (`IntervalError::AfterOpenSpan`) or
before the end of the last span (`IntervalError::StartBeforeLastEnd`), and an
end is refused when no span is open or when it is not after the instant the
span was opened (`IntervalError::NoOpenSpan`). A start at the end of the last
span re-opens it: the two read as one span, as touching spans merge, but an end
must still come after the re-opening start, so the span recorded before it is
never cut.

The open span is *ongoing*: it has started and its end is not known yet.
Openness belongs to the timeline (`is_open`, `open_start`), not to a span: a
`TimeIntervalEvent` always has both bounds, and one ending at `i64::MAX` is an
ordinary span covered until the end of time. Two timelines are equal only when
both are closed or both are open since the same instant.

The open span is known only where the timeline was observed, and only up to a
gap. It covers the run of the extent holding its start, from the start on, so
its stored part stops at the end of that run and `active_duration` counts it up
to there. The runs after it are left out of the extent, unknown, since the span
may have ended in the gap before them. The default extent, everything, is no
claim about the future: a start cuts it at its own instant, so the open span is
known there only. Narrowing the extent (`observe`, `slice`) keeps the span open,
covering only the first run past its start where the narrowing splits it.

While the span is open, `insert` refuses a span ending after the instant it was
opened: `IntervalError::StartBeforeLastEnd` for a span starting at or before
that instant, `IntervalError::AfterOpenSpan` after it. `extend`, which cannot
fail, skips the spans `insert` refuses. Closing the span with `end_at`, even
past the extent, covers what inserting the whole span covers and grows the
extent to the end: over one run of the extent, it gives the timeline inserting
the whole span gives, extent included.

```rust
use chronoloom::{Extent, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let observed = Extent::from_spans(vec![span(0, 100)]);

let mut uptime = TimeIntervalSequence::new("uptime").with_observed(observed.clone());
uptime.start_at(0).unwrap();
uptime.end_at(5).unwrap();
uptime.start_at(20).unwrap();

// Open, known active up to the end of what was observed, unknown after it.
assert!(uptime.is_open());
assert_eq!(uptime[1].bounds(), (20, 100));
assert_eq!(uptime.active_duration(), 85);
assert!(!uptime.is_observed(150));

// Nothing can start once the last span is open.
assert!(uptime.insert(span(30, 40)).is_err());

// The same timeline as the whole spans, once the open one ends.
uptime.end_at(130).unwrap();
let mut whole = TimeIntervalSequence::new("uptime").with_observed(observed);
whole.insert(span(0, 5)).unwrap();
whole.insert(span(20, 130)).unwrap();
assert_eq!(uptime, whole);

// An end with no span open is refused.
assert!(uptime.end_at(140).is_err());
```

The set operations carry openness through: a result is open when it is ongoing
because an operand is. A union is open when an operand is open and neither is
known active to the end of time; an intersection when both are open, or one is
open and the other known active to the end of time; a difference or a symmetric
difference when the open operand is set against one known inactive to the end
of time. Closing a derived open span keeps what the closed spans of its operands
give after it; where that would leave a span apart from the open one, the result
is closed instead. A derived open span may start later than its operands' and
cannot be closed before its own start. Openness is decided operation by
operation, so two expressions with the same spans and extent may differ in it.
`complement` and `transform` give closed timelines: the complement of an open
span is inactive until an end not known yet and unknown after it, which no open
span says.

```rust
use chronoloom::{Extent, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let observed = Extent::from_spans(vec![span(0, 100)]);

let mut uptime = TimeIntervalSequence::new("uptime").with_observed(observed.clone());
uptime.start_at(20).unwrap();
let checks = TimeIntervalSequence::from_spans("checks", vec![span(15, 25)])
    .with_observed(observed);

// Ongoing because `uptime` is, and from 15, where `checks` joins it. Closing it
// keeps what `checks` covers past the end.
let mut either = uptime.union(&checks);
assert_eq!(either.open_start(), Some(15));
either.end_at(22).unwrap();
assert_eq!(either[0].bounds(), (15, 25));

// The complement is closed.
assert!(!uptime.complement().is_open());
```

## Recording events

A `Sequence` is a sequence of either shape whose value type is known at run
time only: one variant per dtype (`Bool`, `Integer`, `Float` and `Text`, each
holding a `TimePointSequence` of its type) and `Interval` for a timeline.
`Sequence::from` wraps a typed sequence, `dtype` names its value type (`None`
for a timeline), and `as_time_point::<T>`, `as_time_interval` and
`into_time_point::<T>` give the typed one back.

A `Sequence` records `Event`s: `record_event` one, `record_batch` many, all or
nothing. Every event is checked before any is recorded, and a refusal is a
`SequenceError`: `ShapeMismatch` for a point into a timeline or an interval
into a point sequence, `DTypeMismatch` for a value of another dtype, and
`Interval` when the timeline refuses an interval, naming the instant. Points go
in through the sequence's `Extend`, which sorts only when they arrived out of
order.

A timeline records the intervals of a batch in time order, whatever order they
come in: by start, and at one start an interval not closed before one with an
end, so `{5, None}` and `{5, Some(8)}` open a span and close it. Each goes in as
`TimeIntervalSequence::record_interval` records one interval on a typed
timeline: an interval with no end opens a span as `start_at` does, an end for
the span open since that start closes it as `end_at` does, and any other
interval is inserted whole, as `insert` does, an end at or before its start
refused.

```rust
use chronoloom::{DType, Event, Sequence, SequenceError, TimeIntervalSequence};
use chronoloom::{TimePointEvent, TimePointSequence, Value};

let mut door = Sequence::from(TimeIntervalSequence::new("door"));

// At one start, the interval not closed goes first: opened at 20, closed at 25.
door.record_batch([
    Event::Interval { start: 20, end: Some(25) },
    Event::Interval { start: 20, end: None },
])?;
assert_eq!(door.as_time_interval().unwrap()[0].bounds(), (20, 25));

// Opened at 40, so a span inside it is refused, and the whole batch with it.
let before = door.clone();
let refused = door.record_batch([
    Event::Interval { start: 40, end: None },
    Event::Interval { start: 45, end: Some(50) },
]);
assert!(matches!(refused, Err(SequenceError::Interval(_))));
assert_eq!(door, before);

// A point sequence takes values of its own dtype only.
let mut temperature = Sequence::from(TimePointSequence::<f64>::new("temperature"));
temperature.record_event(Event::Point(TimePointEvent::new(10, Value::from(21.5))))?;
assert_eq!(
    temperature.record_event(Event::Point(TimePointEvent::new(11, Value::from("hot")))),
    Err(SequenceError::DTypeMismatch { expected: DType::Float, found: DType::Text }),
);
assert_eq!(temperature.len(), 1);
# Ok::<(), SequenceError>(())
```

## Stream systems

A `StreamSystem` holds the sequences of one subject, its streams, each a
`Sequence` under its label. A label is held once: `insert_stream` refuses a
sequence whose label the system already holds (`RecordError::Duplicate`), and
`relabel(old, new)` moves a stream to a new label, changing its sequence's
label with it, refusing an unknown `old` or a `new` another stream holds.
`remove_stream` takes a stream out, `get`, `points::<T>` and `intervals` read
one by label, and `labels` lists them in label order. The system lends no
sequence out mutably, so a stream's label is always the one it is held under.

The system records by label and delegates to its sequences:
`record_stream_event(label, event)` records as `Sequence::record_event` does,
and `record_batch` takes the events of many streams, a `BTreeMap` from label to
events, and records each list as `Sequence::record_batch` does, all or nothing
across streams. If a label is unknown, or any stream refuses its events, no
stream changes. The `RecordError` names the stream: `Unknown`, or `Refused`
holding the stream's `SequenceError`.

```rust
use std::collections::BTreeMap;

use chronoloom::{DType, Event, RecordError, SequenceError, StreamSystem, Value};
use chronoloom::{TimeIntervalSequence, TimePointEvent, TimePointSequence};

let point = |at: i64, value: Value| Event::Point(TimePointEvent::new(at, value));
let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::<String>::new("motion")).unwrap();
room.insert_stream(TimeIntervalSequence::new("door")).unwrap();

// A label is held once.
assert_eq!(
    room.insert_stream(TimeIntervalSequence::new("door")),
    Err(RecordError::Duplicate { stream: "door".to_owned() }),
);
room.relabel("door", "front door").unwrap();
assert_eq!(room.labels().collect::<Vec<_>>(), ["front door", "motion"]);
assert_eq!(room.get("front door").unwrap().label(), "front door");

room.record_batch(BTreeMap::from([
    ("motion".to_owned(), vec![point(10, Value::from("start")), point(25, Value::from("end"))]),
    ("front door".to_owned(), vec![Event::Interval { start: 40, end: Some(50) }]),
])).unwrap();
assert_eq!(room.points::<String>("motion").unwrap().len(), 2);

// The door is a timeline, so points for it refuse the whole batch.
let wrong = BTreeMap::from([
    ("motion".to_owned(), vec![point(30, Value::from("start"))]),
    ("front door".to_owned(), vec![point(30, Value::from("open"))]),
]);
assert!(room.record_batch(wrong).is_err());
assert_eq!(room.points::<String>("motion").unwrap().len(), 2);

// The motion stream holds text, so numbers for it are refused too.
assert_eq!(
    room.record_stream_event("motion", point(30, Value::from(1.5))),
    Err(RecordError::Refused {
        stream: "motion".to_owned(),
        error: SequenceError::DTypeMismatch { expected: DType::Text, found: DType::Float },
    })
);
```

### Datasets

A `StreamSystem` describes a dataset: the recordings of one subject over a
stretch of time. Each piece answers one question.

- **Labels** say which sequence is which.
- **The observed extent** says what was seen. A dataset that stopped early is
  the stream system narrowed with `observe`: every stream ends at the same
  instant, and after it `contains` and `is_observed` are both false.
- **Value types** say what a point means: every point sequence of a system
  carries one of the basic types `bool`, `i64`, `f64` or `String` (the
  `PointValue` trait), so whatever reads the system knows what it reads.
  `Sequence::dtype` names the type of a stream, and `PointValue::DTYPE` that of
  a Rust type.
- **`slice`** cuts every stream to a window of time, keeping labels, and
  narrowing each extent to the window.

```rust
use chronoloom::{Extent, StreamSystem, TimeIntervalEvent, TimeIntervalSequence};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(40, "motion_end".to_owned()),
])).unwrap();
room.insert_stream(TimeIntervalSequence::from_spans("presence", vec![
    TimeIntervalEvent::span(10, 40).unwrap(),
])).unwrap();

// The recording stopped at 50: nothing is known after it.
room.observe(&Extent::from_spans(vec![TimeIntervalEvent::span(i64::MIN, 50).unwrap()]))
    .unwrap();
assert!(!room.intervals("presence").unwrap().is_observed(60));

// A playback window keeps labels.
let window = room.slice(20..45);
let presence = window.intervals("presence").unwrap();
assert_eq!(presence[0].bounds(), (20, 40));
assert!(presence.is_observed(44) && !presence.is_observed(45));
assert_eq!(window.points::<String>("motion").map(|s| s.len()), Some(1));
```

### Modes

A `StreamSystem` is in a mode, a `DatasetMode`: `Batch` (a dataset held whole)
or `Live` (data still arriving). `StreamSystem::batch()` and
`StreamSystem::live()` make an empty system in either, and `set_mode` switches
it. Live mode is a placeholder for now: it behaves exactly as batch mode.

## Processors

Sensors report transitions as point events, or values that cross a threshold.
Turning them into a timeline is not the business of a sequence, which holds
data, extent and the set algebra and nothing else, nor of a stream system,
which holds and records streams: it is a `Processor` evaluated over a
`StreamSystem`. A `Processor` is one recipe: an id of its own (a
`ProcessorId`), a `Recipe` (a state `Formula`, which gives a timeline, or an
`Events` formula, which gives points), and the name of the one output it
produces; `Processor::new(id, output, recipe)` builds one from either. A
`Formula` is data: it can be compared, printed, evaluated against any stream
system and saved. `Processor::evaluate` gives the output over a system, without
changing the system; labelled with the output name, `insert_stream` then files
it under that label, as a stream like any other. A formula reads points through
a `Pattern`, a stream's label and a `Condition` on the values (`Equals`, `NotEquals`, `Greater`, `Within`, `In`,
`And`, `Not` and so on) over the value type of that stream.

`Between` is active from a point matching `start` until the next point matching
`end`. A start while active and an end while inactive do nothing, so a stream
with orphan ends is no error, and an end at the instant a span opened lasts one
tick.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(25, "motion_end".to_owned()),
])).unwrap();

let present = Formula::between(
    Pattern::new("motion", Condition::Equals("motion_start".to_owned())),
    Pattern::new("motion", Condition::Equals("motion_end".to_owned())),
);

// Evaluating leaves the system as it was.
let detector = Processor::new("presence-detector", "present", present);
let mut output = detector.evaluate(&room).unwrap();
assert_eq!(output.as_time_interval().unwrap()[0].bounds(), (10, 25));
assert!(!room.contains("present"));

// Labelled with the output name and inserted, the result is a stream like any other.
output.set_label(detector.output());
room.insert_stream(output).unwrap();
assert_eq!(room.intervals("present").unwrap()[0].bounds(), (10, 25));
```

`While` holds the last sample: a threshold is `Greater`, and a range is `Within`,
which is half-open like a span. The formula is unknown before the first sample
of a run of the extent, and the last sample holds to the end of the run.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("temperature", vec![
    TimePointEvent::new(0, 3.0),
    TimePointEvent::new(10, 7.0),
    TimePointEvent::new(20, 9.0),
    TimePointEvent::new(30, 4.0),
])).unwrap();

let hot = Formula::while_matching(Pattern::new("temperature", Condition::Greater(5.0)));
let mild = Formula::while_matching(Pattern::new(
    "temperature",
    Condition::Within { low: 5.0, high: 8.0 },
));
for processor in [Processor::new("hot", "hot", hot), Processor::new("mild", "mild", mild)] {
    let mut output = processor.evaluate(&room).unwrap();
    output.set_label(processor.output());
    room.insert_stream(output).unwrap();
}

assert_eq!(room.intervals("hot").unwrap()[0].bounds(), (10, 30));
assert_eq!(room.intervals("mild").unwrap()[0].bounds(), (10, 20));
// Nothing is known before the first sample.
assert!(!room.intervals("hot").unwrap().is_observed(-1));
```

A span runs from a start to the next end, across a gap in the extent too, and
is known where the extent was observed. A start that no end follows gives an open
span, read as a start on a timeline is: known active up to the end of the run
of the extent holding it, with the later runs unknown, and over the default
extent known at the start only. `Occurs` is
active for one tick at each matching point, and `Formula::hold(pattern, ticks)`
is active for `ticks` ticks from each one, holds that overlap or touch merging
(it is a `Shift` of `Occurs`, not a variant of its own, and `ticks` must be at
least one: it panics otherwise). `Not`, `And`, `Or` and `Shift` mean exactly
what `complement`, `intersection`, `union` and `transform` mean, three-valued
extents included, except that a `Shift` never fails: a span that reaches the
end of time keeps reaching it, and other bounds saturate.
`conjunctive_normal_form` rewrites a formula as an `And` of `Or`s of literals
that denotes the same spans and extent (whether it is open may differ), and
`Events::Matching` and `Events::changes` are the outputs that are points rather
than a timeline.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("door", vec![
    TimePointEvent::new(10, "open".to_owned()),
    TimePointEvent::new(12, "open".to_owned()),
    TimePointEvent::new(30, "open".to_owned()),
])).unwrap();

// Recently opened: three ticks from each opening, merged where they overlap.
let recent = Formula::hold(Pattern::new("door", Condition::Equals("open".to_owned())), 3);
let recent = Processor::new("recent", "recent", recent).evaluate(&room).unwrap();
let spans: Vec<(i64, i64)> = recent.as_time_interval().unwrap()
    .iter().map(|span| span.bounds()).collect();
assert_eq!(spans, [(10, 15), (30, 33)]);
```

A formula may name the output of another processor, once that output is
inserted as a stream: a processor reads only what the system holds, and the
system runs none of them, so processors that read each other are evaluated, and
their outputs inserted, in the order they depend on each other. A formula
reading its own output is `ProcessError::Cycle`.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(25, "motion_end".to_owned()),
])).unwrap();
room.insert_stream(TimeIntervalSequence::from_spans("door", vec![
    TimeIntervalEvent::span(40, 50).unwrap(),
])).unwrap();

let present = Processor::new("present", "present", Formula::between(
    Pattern::new("motion", Condition::Equals("motion_start".to_owned())),
    Pattern::new("motion", Condition::Equals("motion_end".to_owned())),
));
let occupied = Processor::new(
    "occupied",
    "occupied",
    Formula::state("present").or(Formula::state("door")),
);
// `occupied` reads `present`, which the system does not hold yet.
assert!(occupied.evaluate(&room).is_err());
let mut output = present.evaluate(&room).unwrap();
output.set_label("present");
room.insert_stream(output).unwrap();
let occupied = occupied.evaluate(&room).unwrap();
assert_eq!(occupied.as_time_interval().unwrap().len(), 2);

// A formula reading its own output is a cycle.
let rewriting = Processor::new("loop", "loop", Formula::state("loop"));
assert!(rewriting.check().is_err());
assert!(rewriting.evaluate(&StreamSystem::batch()).is_err());
```

A processor reads a timeline whose last span is open, as recording an interval
with no end leaves it (see Recording events), and its output is open where it
is ongoing because the stream it reads is (see Open spans): `State`, `And` and
`Or` follow the set operations and `Between` gives an open span as above, while
`Not`, `Shift`, `While` and `Occurs` give closed ones.

```rust
use chronoloom::{Event, Formula, Processor, StreamSystem, TimeIntervalSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimeIntervalSequence::new("door")).unwrap();
let closed = Processor::new("closed", "closed", !Formula::state("door"));
let evaluate = |room: &StreamSystem| {
    closed.evaluate(room).unwrap().as_time_interval().unwrap().clone()
};

room.record_stream_event("door", Event::Interval { start: 10, end: None }).unwrap();
assert_eq!(evaluate(&room)[0].bounds(), (i64::MIN, 10));

room.record_stream_event("door", Event::Interval { start: 10, end: Some(25) }).unwrap();
// Fed by a start and an end alone, the door is known up to the end only:
// nothing says what came after it.
assert_eq!(evaluate(&room).len(), 1);
assert!(!evaluate(&room).is_observed(25));

// Opened again at 40: an interval inside the open span is refused.
room.record_stream_event("door", Event::Interval { start: 40, end: None }).unwrap();
assert!(room.record_stream_event("door", Event::Interval { start: 45, end: Some(50) }).is_err());
```

### Step values

A value that holds until it changes (an occupancy, a counter) is not a third
sequence shape: it is a point sequence of its changes read with `While`, as
above. `Formula::while_within(pattern, timeout)` is for a sensor that may go
silent: a sample stops holding `timeout` ticks after it was taken, and until the
next one the formula is unknown, not inactive. `Events::changes(stream)` is the
canonical form of a step, the points of a stream of any value type with each
repeat dropped, for a host that stores or streams only the changes.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{Condition, Events, Formula, Pattern};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(0, 2_i64),
    TimePointEvent::new(10, 9),
    TimePointEvent::new(20, 9),
    TimePointEvent::new(100, 1),
])).unwrap();

// Busy while the last count is above five, trusted for 30 ticks after it.
let busy = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 30);
let busy = Processor::new("busy", "busy", busy).evaluate(&room).unwrap();
let steps = Processor::new("steps", "steps", Events::changes("count")).evaluate(&room).unwrap();

let busy = busy.as_time_interval().unwrap();
assert_eq!(busy[0].bounds(), (10, 50));
// From 50 to 100 the sensor was silent: unknown, not inactive.
assert!(!busy.contains(70) && !busy.is_observed(70));

// The repeat at 20 is dropped.
let steps = steps.as_time_point::<i64>().unwrap();
let changes: Vec<(i64, i64)> = steps.iter().map(|e| (e.timestamp(), *e.value())).collect();
assert_eq!(changes, [(0, 2), (10, 9), (100, 1)]);
```

### Declared inputs

A processor may say what it expects of the streams it reads, with
`Processor::with_input(stream, Input)`: a timeline, or points of a value type
named by its `DType` (see Values and events of any type). `Processor::validate`
then lists every problem without a system, in a stable order (the cycle first,
then the reads of the formula), and evaluating it over a `StreamSystem` refuses
a stream that contradicts a declaration. Without declarations, a processor reads
each stream as its formula reads it.

```rust
use chronoloom::{Processor, StreamSystem};
use chronoloom::{DType, Formula, Input, TimePointSequence};

let processor = Processor::new("open", "open", Formula::state("door").or(Formula::state("shut")))
    .with_input("door", Input::Timeline)
    .with_input("temperature", Input::Points(DType::Float));

// `shut` is neither the output nor a declared input.
assert_eq!(processor.validate().unwrap_err().len(), 1);

// A system whose `temperature` holds integers contradicts the declaration.
let mut system = StreamSystem::batch();
system.insert_stream(TimePointSequence::<i64>::new("temperature")).unwrap();
assert!(processor.evaluate(&system).is_err());
```

## Cleaning a stream

A recorded stream always stays as it was recorded: no processor rewrites it,
and a processor reading its own output is `ProcessError::Cycle`. Cleaning or
filtering a stream is a processor writing a new stream, such as
`motion.clean`, evaluated over the system and inserted under its own label.

```rust
use std::collections::BTreeMap;

use chronoloom::{Condition, Event, Events, Pattern, Processor, StreamSystem};
use chronoloom::{TimePointEvent, TimePointSequence, Value};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::<String>::new("motion")).unwrap();

room.record_batch(BTreeMap::from([("motion".to_owned(), vec![
    Event::Point(TimePointEvent::new(1, Value::from("noise"))),
    Event::Point(TimePointEvent::new(2, Value::from("start"))),
])])).unwrap();

let clean = Processor::new(
    "motion.clean",
    "motion.clean",
    Events::Matching(Pattern::new("motion", Condition::NotEquals("noise".to_owned()))),
);
let mut output = clean.evaluate(&room).unwrap();
output.set_label(clean.output());
room.insert_stream(output).unwrap();

assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
assert_eq!(room.points::<String>("motion.clean").unwrap().len(), 1);
```

## Saving and loading

Behind the `serde` feature, which is off by default and adds the `serde`
dependency (`cargo add chronoloom --features serde`), every type that holds data
implements `Serialize` and `Deserialize`, for any self-describing format. The
examples use JSON, and need the feature, so they are marked `ignore` here and
run as doctests of the `serialisation` module. A `TimePointSequence`, a
`TimeIntervalSequence`, a `StreamSystem` and a `Processor` are documents that
start with a format version, `{ "format": 3, .. }`; what is nested in them
carries none, and a reader refuses any version it does not know.
A sequence is saved with its `label` and, when it has one, its `unit`
(`"unit": "milliseconds"`; the key is left out when there is none). A system is
saved as its mode (`"mode": "batch"` or `"live"`) and its streams, each a
sequence document whose label is its key; a processor is a document of its own.

```rust,ignore
use chronoloom::{
    Condition, Formula, Pattern, Processor, StreamSystem, TimePointEvent, TimePointSequence,
};

let mut system = StreamSystem::batch();
system.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(3, 4_i64),
    TimePointEvent::new(9, 8_i64),
]))?;

let saved = serde_json::to_string(&system)?;
let loaded: StreamSystem = serde_json::from_str(&saved)?;
assert_eq!(loaded, system);

// A processor is a document of its own, and a loaded one has been checked.
let processor = Processor::new(
    "busy",
    "busy",
    Formula::occurs(Pattern::new("count", Condition::Greater(5_i64))),
);
let rules = serde_json::to_string(&processor)?;
let rules: Processor = serde_json::from_str(&rules)?;
assert_eq!(rules, processor);

// A reader refuses any format version it does not know.
let future = saved.replacen(r#""format":3"#, r#""format":4"#, 1);
assert!(serde_json::from_str::<StreamSystem>(&future).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Loading validates. A document that loads gives values whose invariants hold, as
though they had been built in code: spans that overlap, touch or come unsorted
are normalized, and one that ends before it starts is refused; point events are
sorted, ties keeping their stored order; data outside the extent a sequence was
observed over is refused (a point stamped `i64::MAX` excepted, as documented);
and a processor must pass `Processor::check`, so a stored processor that loads
is a valid one. A refusal says what was wrong and names the stream's label, and
a label that appears twice in a system is refused.

The point streams of a system and the patterns of a processor are tagged with
the `DType` of their values, as a `DType` is saved: `"bool"`, `"integer"` (for
`i64`), `"float"` (for `f64`) or `"text"` (for `String`): a closed set, the
value types a system accepts, so loading a document with another tag is an
error naming the tag and the stream's label. A tag is read as text only: a number
(which `serde` would otherwise read as the index of a tag), or any other value
that is not text, is an error naming the `type` field and the stream's label. A tag
or a key given as bytes that are valid UTF-8, as some formats write strings,
reads as the same text.

A float is a JSON number when it is finite; JSON has no number for the others,
so a NaN, `inf` and `-inf` are written as the text `"NaN"`, `"Infinity"` and
`"-Infinity"` and load back as they were saved (a NaN as `f64::NAN`). This
holds in a system, in a processor's patterns, and in a `TimePointSequence<f64>`
saved as a document of its own; a float nested in another value type of such a
sequence, such as an `Option<f64>`, is written as `serde` writes it, which
`serde_json` writes as `null` when it is not finite. So is the float of a
`Value` or an `Event`: a `Value::Float` of a NaN saved with `serde_json` reads
`{"float": null}`, and does not load back. A finite float is written with the shortest digits that read back as it, and loads back
bit for bit when the parser rounds correctly. The parser is yours: with
`serde_json`, turn on its `float_roundtrip` feature
(`cargo add serde_json --features float_roundtrip`). The `serde` feature of
this crate does not turn it on, so that `serde` users of other formats do not
get `serde_json` (the `json-schema` feature does, through the `serde_json` it
adds). Without it, some values load one unit in the last place off, for
example `3e-300` and `0.9856906946328695`.

The version history and the shapes are in the `serialisation` module
documentation.

### A JSON Schema

The declarations of a processor (see Declared inputs) are saved in an `inputs`
array of its document. Behind the `json-schema` feature, which implies `serde`
and adds `schemars` and `serde_json`,
`chronoloom::serialisation::processor_json_schema()` returns the JSON Schema of
the processor document for editors and servers.

```rust,ignore
use chronoloom::serialisation::processor_json_schema;
use chronoloom::{DType, Formula, Input, Processor};

let processor = Processor::new("open", "open", Formula::state("door").or(Formula::state("shut")))
    .with_input("door", Input::Timeline)
    .with_input("temperature", Input::Points(DType::Float));

// Once inputs are declared, `shut` must be one of them.
assert_eq!(processor.validate().unwrap_err().len(), 1);

// The schema describes the document that is saved, `inputs` included.
let schema = processor_json_schema();
assert_eq!(schema["properties"]["format"]["const"], 3);
assert!(schema["properties"]["inputs"].is_object());
```

## Not here yet

What is open:

- Two intervals intersect and unite, and nothing more: there are no Allen
  relations (before, meets, overlaps and so on) between them.
- A `Unit` is one of `Seconds` and `Milliseconds`, and only names the unit:
  nothing converts values between units or prints a value with its unit.
- A `StreamSystem` runs no processors: each is evaluated once over the data
  the system holds, with `Processor::evaluate`, and its output inserted by
  hand. Nothing is re-evaluated as data arrives, in either mode: there is no
  live processing and no incremental evaluation.
- A point sequence of a system carries `bool`, `i64`, `f64` or `String`
  values only: no values of a type of your own, and no records of named fields.
- Sequences have `range`, `nearest`, `slice` and `contains`, and no further
  queries such as the gaps or the coverage of a timeline, and the set algebra
  is defined for `TimeIntervalSequence` only, not for `TimePointSequence`.
- The complement of an open span, inactive until an end that is not known yet,
  is closed, known up to the end of the extent: nested negations of an open
  timeline lose that it is ongoing.
- A start forgets the runs of the extent after its own, so a timeline fed a
  start and an end across a gap of an extent set beforehand (`with_observed`,
  `observe`), is not `Between` over the same points: over
  `[0, 20) ∪ [30, 60)`, a start at 10 and an end at 40 give `[10, 40)`
  observed over `[0, 40)`, the gap active and `[40, 60)` unknown, where
  `Between` gives `[10, 20) ∪ [30, 40)` with the gap unknown and `[40, 60)`
  inactive.
- Openness of a derived timeline is decided operation by operation, so two
  formulas with the same spans and extent may differ in it, and
  `conjunctive_normal_form` may change it.

## Python

Python bindings are published separately as
[`chronoloompy`](https://pypi.org/project/chronoloompy/), an API over this
crate that keeps data in Rust memory and hands Python zero-copy NumPy views of
it.

## Development

This crate must never depend on pyo3 — that is what makes it usable from any
Rust project — and with default features it depends on nothing at all.

Every `rust` block in this file is compiled and run by `cargo test`; the blocks
marked `ignore` need a feature and run as doctests of the `serialisation` module.

## License

MIT — see [LICENSE](LICENSE).
