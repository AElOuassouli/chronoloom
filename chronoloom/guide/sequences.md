# Sequences

## Point sequences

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

## Labels and units

Every sequence carries a `label`, the first argument of its constructors: a
plain string that says what it records and is its identity. `set_label`
replaces it. A sequence may also name a `Unit`, `Seconds` or `Milliseconds`:
the unit its values are in for a point sequence, a statement the caller
attaches for a timeline, which holds no values. It has none at first, and
`unit` and `set_unit` read and replace it. A unit is a statement about the
data, never the unit of the instants: nothing converts between units.

## Timelines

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
(see [What was observed](what-was-observed.md)) and are open in the same way
(see [Open spans](open-spans.md)), however they were built. `covers_same` asks about the coverage alone, for timelines
labelled differently.

## Set algebra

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
