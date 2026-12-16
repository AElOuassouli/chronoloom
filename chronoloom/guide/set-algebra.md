# Set algebra

Two interval sequences combine with the usual set algebra. Both operands are borrowed and
left untouched; each operation returns a new sequence. Since both are already
ordered, each is a single pass over the two — linear, with no sorting.

```rust
use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

// Both observed over the same hundred ticks (see what was observed).
let day = ObservationTime::new(0, 100).unwrap();
let up = TimeIntervalSequence::from_spans("up", vec![
    TimeIntervalEvent::span(0, 100).unwrap(),
])
.with_observation_time(day);
let maintenance = TimeIntervalSequence::from_spans("maintenance", vec![
    TimeIntervalEvent::span(10, 20).unwrap(),
    TimeIntervalEvent::span(30, 40).unwrap(),
])
.with_observation_time(day);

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
two interval sequences.

A set operation, `complement` and `transform` label their result out of their
operands' labels, as `up ∩ maintenance` above: `A ∪ B`, `A ∩ B`, `A \ B`,
`A △ B`, `¬A` and `A[alpha, beta]`. An operand is written in parentheses when
its label holds a space outside parentheses and square brackets, or when its
brackets are unbalanced, and a transformed complement is written `(¬A)[1, 2]`.
A set operation keeps the unit when both operands have the same one, and gives
none otherwise.
