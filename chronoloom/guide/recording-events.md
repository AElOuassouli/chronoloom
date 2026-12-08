# Recording events

A `Sequence` is a sequence of either shape whose value type is known at run
time only: one variant per dtype (`Bool`, `Integer`, `Float` and `Text`, each
holding a `TimePointSequence` of its type) and `Interval` for a timeline.
`Sequence::from` wraps a typed sequence, `dtype` names its value type (`None`
for a timeline), and `as_time_point::<T>`, `as_time_interval` and
`into_time_point::<T>` give the typed one back.

## Recording and refusals

A `Sequence` records `Event`s: `record_event` one, `record_batch` many, all or
nothing. Every event is checked before any is recorded, and a refusal is a
`SequenceError`: `ShapeMismatch` for a point into a timeline or an interval
into a point sequence, `DTypeMismatch` for a value of another dtype, and
`Interval` when the timeline refuses an interval, naming the instant. Points go
in through the sequence's `Extend`, which sorts only when they arrived out of
order.

## Intervals in a batch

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
