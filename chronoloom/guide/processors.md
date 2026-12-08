# Processors

Sensors report transitions as point events, or values that cross a threshold.
Turning them into a timeline is not the business of a sequence, which holds
data, its observation time and the set algebra and nothing else, nor of a stream system,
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

## Between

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

## While

`While` holds the last sample: a threshold is `Greater`, and a range is `Within`,
which is half-open like a span. The formula is unknown before the first sample
of the observation time, and the last sample holds to its end.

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

## Spans, holds and logical formulas

A span runs from a start to the next end, and is known where its streams were
observed. A start that no end follows gives an open span, read as a start on a
timeline is: known active up to the end of the observation time, and on a new
timeline at the start only, the observation time growing from its data. `Occurs` is
active for one tick at each matching point, and `Formula::hold(pattern, ticks)`
is active for `ticks` ticks from each one, holds that overlap or touch merging
(it is a `Shift` of `Occurs`, not a variant of its own, and `ticks` must be at
least one: it panics otherwise). `Not`, `And`, `Or` and `Shift` mean exactly
what `complement`, `intersection`, `union` and `transform` mean, observation
times included, except that a `Shift` never fails: a span that reaches the
end of time keeps reaching it, and other bounds saturate.
`conjunctive_normal_form` rewrites a formula as an `And` of `Or`s of literals
that denotes the same spans and observation time (whether it is open may differ), and
`Events::Matching` and `Events::changes` are the outputs that are points rather
than a timeline.

```rust
use chronoloom::{ObservationTime, Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("door", vec![
    TimePointEvent::new(10, "open".to_owned()),
    TimePointEvent::new(12, "open".to_owned()),
    TimePointEvent::new(30, "open".to_owned()),
]).with_observation_time(ObservationTime::everything())).unwrap();

// Recently opened: three ticks from each opening, merged where they overlap.
let recent = Formula::hold(Pattern::new("door", Condition::Equals("open".to_owned())), 3);
let recent = Processor::new("recent", "recent", recent).evaluate(&room).unwrap();
let spans: Vec<(i64, i64)> = recent.as_time_interval().unwrap()
    .iter().map(|span| span.bounds()).collect();
assert_eq!(spans, [(10, 15), (30, 33)]);
```

## Processors that read each other

A formula may name the output of another processor, once that output is
inserted as a stream: a processor reads only what the system holds, and the
system runs none of them, so processors that read each other are evaluated, and
their outputs inserted, in the order they depend on each other. A formula
reading its own output is `ProcessError::Cycle`.

```rust
use chronoloom::{ObservationTime, Processor, StreamSystem};
use chronoloom::{Condition, Formula, Pattern};
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence};

// Both streams were recording over [0, 100).
let recording = ObservationTime::new(0, 100).unwrap();
let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(25, "motion_end".to_owned()),
]).with_observation_time(recording)).unwrap();
room.insert_stream(TimeIntervalSequence::from_spans("door", vec![
    TimeIntervalEvent::span(40, 50).unwrap(),
]).with_observation_time(recording)).unwrap();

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

## Open spans

A processor reads a timeline whose last span is open, as recording an interval
with no end leaves it (see [Recording events](recording-events.md)), and its output is open where it
is ongoing because the stream it reads is (see [Open spans](open-spans.md)): `State`, `And` and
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

room.record_stream_event("door", Event::Interval { start: 0, end: Some(5) }).unwrap();
room.record_stream_event("door", Event::Interval { start: 10, end: None }).unwrap();
// Known closed between the two spans, and unknown after the start.
assert_eq!(evaluate(&room)[0].bounds(), (5, 10));
assert!(evaluate(&room).is_observed(10) && !evaluate(&room).is_observed(11));

room.record_stream_event("door", Event::Interval { start: 10, end: Some(25) }).unwrap();
// Fed by starts and ends alone, the door is known up to the last end only:
// nothing says what came after it.
assert_eq!(evaluate(&room).len(), 1);
assert!(!evaluate(&room).is_observed(25));

// Opened again at 40: an interval inside the open span is refused.
room.record_stream_event("door", Event::Interval { start: 40, end: None }).unwrap();
assert!(room.record_stream_event("door", Event::Interval { start: 45, end: Some(50) }).is_err());
```

## Step values

A value that holds until it changes (an occupancy, a counter) is not a third
sequence shape: it is a point sequence of its changes read with `While`, as
above. `Formula::while_within(pattern, timeout)` is for a sensor that may go
silent: a sample stops holding `timeout` ticks after it was taken, and until the
next one the formula is inactive; after the last one's timeout it is unknown.
The observation time is one span, so a silence between two samples cannot be unknown. `Events::changes(stream)` is the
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
// From 50 to 100 the sensor was silent: inactive until the next sample.
assert!(!busy.contains(70) && busy.is_observed(70));

// The repeat at 20 is dropped.
let steps = steps.as_time_point::<i64>().unwrap();
let changes: Vec<(i64, i64)> = steps.iter().map(|e| (e.timestamp(), *e.value())).collect();
assert_eq!(changes, [(0, 2), (10, 9), (100, 1)]);
```

## Declared inputs

A processor may say what it expects of the streams it reads, with
`Processor::with_input(stream, Input)`: a timeline, or points of a value type
named by its `DType` (see [Values and events of any type](primitives.md#values-and-events-of-any-type)). `Processor::validate`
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
