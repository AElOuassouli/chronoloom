# Stream systems

A `StreamSystem` holds the sequences of one subject, its streams, each a
`Sequence` under its label. A label is held once: `insert_stream` refuses a
sequence whose label the system already holds (`RecordError::Duplicate`), and
`relabel(old, new)` moves a stream to a new label, changing its sequence's
label with it, refusing an unknown `old` or a `new` another stream holds.
`remove_stream` takes a stream out, `get`, `points::<T>` and `intervals` read
one by label, and `labels` lists them in label order. The system lends no
sequence out mutably, so a stream's label is always the one it is held under.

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

## Datasets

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

## Modes

A `StreamSystem` is in a mode, a `DatasetMode`: `Batch` (a dataset held whole)
or `Live` (data still arriving). `StreamSystem::batch()` and
`StreamSystem::live()` make an empty system in either, and `set_mode` switches
it. Live mode is a placeholder for now: it behaves exactly as batch mode.
