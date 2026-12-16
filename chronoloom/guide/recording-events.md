# Recording events

A `Sequence` is a sequence of either shape whose value type is known at run
time only: one variant per dtype (`Bool`, `Integer`, `Float` and `Text`, each
holding a `TimePointSequence` of its type) and `Interval` for an interval sequence.
`Sequence::from` wraps a typed sequence, `dtype` names its value type (`None`
for an interval sequence), and `as_time_point::<T>`, `as_time_interval` and
`into_time_point::<T>` give the typed one back.

## Recording and refusals

A `Sequence` records `Event`s: `record_event` one, `record_batch` many, all or
nothing. Every event is checked before any is recorded, and a refusal is a
`SequenceError`: `ShapeMismatch` for a point into an interval sequence or an interval
into a point sequence, `DTypeMismatch` for a value of another dtype, and
`Interval` when the interval sequence refuses an interval, naming the instant. Points go
in through the sequence's `Extend`, which sorts only when they arrived out of
order.

## Intervals in a batch

An interval sequence records the intervals of a batch in time order, whatever order they
come in: by start, and at one start an interval not closed before one with an
end. Each goes in as `TimeIntervalSequence::record_interval` records one
interval on a typed interval sequence: an interval with no end opens a span as
`start_at` does, an end for the span open since that start closes it as
`end_at` does, and any other interval is inserted whole, as `insert` does, an
end at or before its start refused. One pair reads otherwise: an interval not
closed and an interval with an end at the same start, in one batch, are a span
open since that start with what the closed one spans recorded across it, the
furthest end when there are several. So `{5, None}` and `{5, Some(8)}`, in
either order, give a span open since 5 that holds `[5, 8)` whatever its end,
while `{5, Some(8)}` alone is the closed span `[5, 8)`, or closes the span an
earlier batch opened at 5. This is how `Sequence::events` writes an open span
something was recorded across, so recording those events in one batch rebuilds
it.

```rust
use chronoloom::{DType, Event, Sequence, SequenceError, TimeIntervalSequence};
use chronoloom::{TimePointEvent, TimePointSequence, Value};

let mut door = Sequence::from(TimeIntervalSequence::new("door"));

// Opened at 20, then closed at 25 by a later batch.
door.record_event(Event::Interval { start: 20, end: None })?;
door.record_event(Event::Interval { start: 20, end: Some(25) })?;
assert_eq!(door.as_time_interval().unwrap()[0].bounds(), (20, 25));

// In one batch, the pair is a span open since 30 that holds `[30, 35)`.
let mut window = Sequence::from(TimeIntervalSequence::new("window"));
window.record_batch([
    Event::Interval { start: 30, end: Some(35) },
    Event::Interval { start: 30, end: None },
])?;
let window = window.as_time_interval().unwrap();
assert_eq!(window.open_start(), Some(30));
assert!(window.contains(34));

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
