# What was observed

A timeline with no span after `t` reads as "inactive after `t`", whether the
data stopped, the sensor was offline, or it has not arrived yet. Every sequence
therefore carries an `Extent`, the instants it was observed over: one span
`[start, end)`, or no instant at all. Inside it, no span means inactive;
outside it, nothing is known.
`contains` keeps asking whether an instant is active, and `is_observed` tells
inactive from unknown.

A new sequence is observed over no instant, and its extent grows from its
data: recording an event widens it to the smallest span holding the extent and
the event. A point at `t` adds `[t, t + 1)`, a span adds itself, and a start
adds its own instant; a point at `i64::MAX` is kept, and adds nothing.
`Extent::everything()` says "observed always", given with `with_observed`.

```rust
use chronoloom::{Extent, TimePointEvent, TimePointSequence};

let mut readings = TimePointSequence::new("readings");
assert_eq!(readings.observed(), &Extent::nothing());

readings.insert(TimePointEvent::new(2, 1.5));
readings.insert(TimePointEvent::new(7, 1.8));
assert_eq!(readings.observed().as_slice()[0].bounds(), (2, 8));
// No reading at 5, and known so; nothing is known at 9.
assert!(readings.get(5).is_empty() && readings.is_observed(5));
assert!(!readings.is_observed(9));
```

A set operation is observed where both operands are, and its spans are cut
there: what one side alone saw is lost. A transform is observed where the whole
window each instant reads was. `complement` is the observed instants that are
not active, `¬A`, over the same extent.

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

// Another sensor watched [5, 30). The union is observed where both were,
// [5, 10): what `other` alone saw at 23 is unknown there.
let other = TimeIntervalSequence::from_spans("other", vec![span(6, 8), span(22, 25)])
    .with_observed(seen(5, 30));
let either = up.union(&other);
assert!(either.contains(7) && either.is_observed(9));
assert!(!either.contains(23) && !either.is_observed(23));

// An event outside the extent grows it to the one span holding both, since
// it proves the instant was seen: the instants between are known inactive.
let mut up = up;
up.insert(span(40, 45)).unwrap();
assert!(up.is_observed(42));
assert!(up.is_observed(20) && !up.contains(20));
```

`with_observed` sets the extent and cuts the data to it, and
`StreamSystem::observe` narrows every member at once. Equality includes the
extent; `covers_same` does not.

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

// Both streams were recording over [0, 100).
let recording = Extent::from_spans(vec![TimeIntervalEvent::span(0, 100).unwrap()]);
let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(40, "motion_end".to_owned()),
]).with_observed(recording.clone())).unwrap();
room.insert_stream(TimeIntervalSequence::from_spans("presence", vec![
    TimeIntervalEvent::span(10, 40).unwrap(),
]).with_observed(recording)).unwrap();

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
