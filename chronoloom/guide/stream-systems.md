# Stream systems

A `StreamSystem` holds the sequences of one subject, its streams, each a
`Sequence` under its label; `StreamSystem::batch()` makes an empty one. A label
is held once: `insert_stream` refuses a sequence whose label the system already
holds (`RecordError::Duplicate`), and `relabel(old, new)` moves a stream to a
new label, changing its sequence's label with it, refusing an unknown `old` or
a `new` another stream holds. `remove_stream` takes a stream out, `get`,
`points::<T>` and `intervals` read one by label, and `labels` lists them in
label order. The system lends no sequence out mutably, so a stream's label is
always the one it is held under.

## Recording by label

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

// The door is an interval sequence, so points for it refuse the whole batch.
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

## When the system was recording

The system has an observation time of its own, `observation_time()`, `None`
for a new system: when it was recording. Every stream shares it. Recording
into any stream grows it to the hull of what every stream was observed over,
and every stream gets it, so a stream that said nothing while another reported
is known inactive there, and an open span is stored up to the shared end.
`insert_stream` grows it to cover the inserted stream, and
`set_observation_time` widens it, refusing one that does not cover it
(`RecordError::NotCovering`). `observe` and `slice` narrow it, cutting the
data outside. A refused change leaves it as it was.

A result built by an operator, such as `evaluate` returns for an expression
over the system's streams, is observed over the whole range,
`ObservationTime::everything()`. Inserted as it is, it widens every stream
to that range, where instants nobody recorded read known inactive. Narrow
such a result to your own window first, with
`Sequence::with_observation_time`, or let `derive` evaluate expressions under
names of your own and insert every result narrowed to the system's
observation time, which it leaves unchanged: all of them, or none when any
name is taken or any expression fails.

```rust
use std::collections::BTreeMap;

use chronoloom::{Event, ObservationTime, StreamSystem, TimeIntervalSequence};

let mut house = StreamSystem::batch();
house.insert_stream(TimeIntervalSequence::new("kitchen")).unwrap();
house.insert_stream(TimeIntervalSequence::new("hall")).unwrap();
house.record_batch(BTreeMap::from([
    ("kitchen".to_owned(), vec![Event::Interval { start: 0, end: Some(10) }]),
    ("hall".to_owned(), vec![Event::Interval { start: 20, end: None }]),
])).unwrap();

// Both streams are observed over [0, 21): the kitchen is known inactive at 20.
let recording = ObservationTime::new(0, 21).unwrap();
assert_eq!(house.observation_time(), Some(recording));
let kitchen = house.intervals("kitchen").unwrap();
assert!(kitchen.is_observed(20) && !kitchen.contains(20));

// Widening it extends the hall's open span to the new end.
house.set_observation_time(ObservationTime::new(0, 60).unwrap()).unwrap();
assert_eq!(house.intervals("hall").unwrap()[0].bounds(), (20, 60));
assert!(house.intervals("hall").unwrap().is_open());
```

Narrowing the end of the observation time forgets what comes after it, and
the system does not remember it was forgotten: a later record grows the shared
observation time back, and every stream reads known inactive over the regrown
stretch. A span cut there is not restored, and a stream whose open span
started at or after the new end is closed, so it reads known inactive until
its end arrives, though it is in fact ongoing; the end then lands as a closed
span. Narrowing the start is safe while nothing is recorded before the new
start; a record there grows the observation time back the same way. A live
host that narrows the end should do it only when it means to stop recording
there.

```rust
use std::collections::BTreeMap;

use chronoloom::{Event, ObservationTime, StreamSystem, TimeIntervalSequence};

let mut house = StreamSystem::live();
house.insert_stream(TimeIntervalSequence::new("kitchen")).unwrap();
house.insert_stream(TimeIntervalSequence::new("hall")).unwrap();
house.record_batch(BTreeMap::from([
    ("kitchen".to_owned(), vec![Event::Interval { start: 0, end: Some(10) }]),
    ("hall".to_owned(), vec![Event::Interval { start: 20, end: None }]),
])).unwrap();

// Narrowed to [0, 5): the kitchen's span is cut, the hall is closed.
house.observe(&ObservationTime::new(0, 5).unwrap()).unwrap();
assert!(!house.intervals("hall").unwrap().is_open());

// Recording grows the observation time back to [0, 41): both streams read
// known inactive where they were active or ongoing.
house.record_stream_event("kitchen", Event::Interval { start: 30, end: Some(41) }).unwrap();
let kitchen = house.intervals("kitchen").unwrap();
assert!(kitchen.is_observed(7) && !kitchen.contains(7));
let hall = house.intervals("hall").unwrap();
assert!(hall.is_observed(25) && !hall.contains(25));

// The hall's end lands as a closed span.
house.record_stream_event("hall", Event::Interval { start: 20, end: Some(50) }).unwrap();
assert_eq!(house.intervals("hall").unwrap()[0].bounds(), (20, 50));
```
