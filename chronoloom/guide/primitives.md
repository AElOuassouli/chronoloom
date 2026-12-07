# Primitives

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

## Operations on a pair of intervals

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

## Values and events of any type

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
  does (see [Recording events](recording-events.md)).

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
