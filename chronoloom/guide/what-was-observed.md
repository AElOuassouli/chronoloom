# What was observed

An interval sequence with no span after `t` reads as "inactive after `t`", whether the
data stopped, the sensor was offline, or it has not arrived yet. Every sequence
therefore carries its **observation time**, the instants it was observed over:
`T_obs = [t_start, t_end)`, an `ObservationTime` whose `duration` is
`t_end − t_start`, or `None` when no instant was observed. An instant is then
active, inactive inside `T_obs` with no span there, or unknown outside it.
`contains` keeps asking whether an instant is active, and `is_observed` tells
inactive from unknown.

A new sequence is observed over no instant, and its observation time grows
from its data: recording an event widens it to the smallest span holding the
observation time and the event, their hull. A point at `t` adds `[t, t + 1)`, a
span adds itself, and a start adds its own instant. A point at `i64::MAX`, the
one instant no observation time covers, is kept and adds nothing, until
narrowing drops it (the `ObservationTime` documentation says when).
`ObservationTime::everything()` says "observed always", given with
`with_observation_time`.

Points at 2 and 7 are observed over `[2, 8)`, a duration of 6 and not 5: a
point covers one tick, `[t, t + 1)`, so the observation time ends after the
last event, not at it. Between them, "no data" reads as known inactive, and
that reading is provisional: a point at 5 recorded late, out of order, turns
the instant from inactive to active.

```rust
use chronoloom::{ObservationTime, TimePointEvent, TimePointSequence};

let mut readings = TimePointSequence::new("readings");
assert_eq!(readings.observation_time(), None);

readings.insert(TimePointEvent::new(2, 1.5));
readings.insert(TimePointEvent::new(7, 1.8));
let observed = readings.observation_time().unwrap();
assert_eq!(observed, ObservationTime::new(2, 8).unwrap());
assert_eq!(observed.duration(), 6);
// No reading at 5, and known so; nothing is known at 9.
assert!(readings.get(5).is_empty() && readings.is_observed(5));
assert!(!readings.is_observed(9));

// A reading at 5 arrives late: the instant is now active.
readings.insert(TimePointEvent::new(5, 1.6));
assert_eq!(readings.get(5).len(), 1);
assert_eq!(readings.observation_time(), Some(observed));
```

A set operation is observed where both operands are, and its spans are cut
there: what one side alone saw is lost. This is weak Kleene logic (Bochvar's):
an operation is known only where both sides are, so `unknown ∨ true` is
unknown, unlike SQL's `NULL`, where it is true. Distributivity and De Morgan's
laws hold; the laws that let one side decide alone, such as `a ∨ ¬a = ⊤`, do
not (see [Not here yet](not-here-yet.md)). A transform is observed where the whole
window each instant reads was. `complement` is the observed instants that are
not active, `¬A`, over the same observation time.

```rust
use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let seen = |start, end| ObservationTime::new(start, end).unwrap();

// Observed over [0, 10) only: what happens after that is unknown.
let up = TimeIntervalSequence::from_spans("up", vec![span(2, 5)])
    .with_observation_time(seen(0, 10));
assert!(!up.contains(7) && up.is_observed(7));
assert!(!up.contains(20) && !up.is_observed(20));

let down = up.complement();
assert!(down.contains(7) && !down.contains(3));

// Another sensor watched [5, 30). The union is observed where both were,
// [5, 10): what `other` alone saw at 23 is unknown there.
let other = TimeIntervalSequence::from_spans("other", vec![span(6, 8), span(22, 25)])
    .with_observation_time(seen(5, 30));
let either = up.union(&other);
assert!(either.contains(7) && either.is_observed(9));
assert!(!either.contains(23) && !either.is_observed(23));

// An event outside the observation time grows it to the one span holding
// both, since it proves the instant was seen: the instants between are known
// inactive.
let mut up = up;
up.insert(span(40, 45)).unwrap();
assert!(up.is_observed(42));
assert!(up.is_observed(20) && !up.contains(20));
```

`with_observation_time` sets the observation time and cuts the data to it, and
`StreamSystem::observe` narrows the system's and every stream's at once.
Equality includes the observation time; `covers_same` does not.

## Datasets

A `StreamSystem` describes a dataset: the recordings of one subject over a
stretch of time. Each piece answers one question.

- **Labels** say which sequence is which.
- **The observation time** says what was seen. The system has one, when it was
  recording, and every stream shares it: recording into any stream grows it
  for all of them, so a stream that did not report is known inactive while
  another did. `set_observation_time` widens it, refusing one that does not
  cover it. A dataset that stopped early is the stream system narrowed with
  `observe`: every stream ends at the same instant, and after it `contains`
  and `is_observed` are both false.
- **Value types** say what a point means: every point sequence of a system
  carries one of the basic types `bool`, `i64`, `f64` or `String` (the
  `PointValue` trait), so whatever reads the system knows what it reads.
  `Sequence::dtype` names the type of a stream, and `PointValue::DTYPE` that of
  a Rust type.
- **`slice`** cuts every stream to a window of time, keeping labels, and
  narrowing each observation time to the window.

```rust
use chronoloom::{ObservationTime, StreamSystem, TimeIntervalEvent, TimeIntervalSequence};
use chronoloom::{TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("motion", vec![
    TimePointEvent::new(10, "motion_start".to_owned()),
    TimePointEvent::new(40, "motion_end".to_owned()),
])).unwrap();
room.insert_stream(TimeIntervalSequence::from_spans("presence", vec![
    TimeIntervalEvent::span(10, 40).unwrap(),
])).unwrap();
// The streams share the hull of their data.
assert_eq!(room.observation_time(), Some(ObservationTime::new(10, 41).unwrap()));

// The system was recording over [0, 100), and every stream with it.
let recording = ObservationTime::new(0, 100).unwrap();
room.set_observation_time(recording).unwrap();
assert_eq!(room.get("presence").unwrap().observation_time(), Some(recording));
assert!(room.set_observation_time(ObservationTime::new(20, 100).unwrap()).is_err());

// The recording stopped at 50: nothing is known after it.
room.observe(&ObservationTime::new(i64::MIN, 50).unwrap()).unwrap();
assert!(!room.intervals("presence").unwrap().is_observed(60));

// A playback window keeps labels.
let window = room.slice(20..45);
let presence = window.intervals("presence").unwrap();
assert_eq!(presence[0].bounds(), (20, 40));
assert!(presence.is_observed(44) && !presence.is_observed(45));
assert_eq!(window.points::<String>("motion").map(|s| s.len()), Some(1));
```
