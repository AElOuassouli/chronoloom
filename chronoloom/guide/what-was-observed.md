# What was observed

A timeline with no span after `t` reads as "inactive after `t`", whether the
data stopped, the sensor was offline, or it has not arrived yet. Every sequence
therefore carries an `Extent`, the instants it was observed over, which starts
as everything. Inside it, no span means inactive; outside it, nothing is known.
`contains` keeps asking whether an instant is active, and `is_observed` tells
inactive from unknown.

Operations keep a result wherever it can be decided: a union is active where
either side is known active, even where the other was not observed. `complement`
is the observed instants that are not active, `¬A`.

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

// Another sensor watched [20, 30) and saw activity there. The union is active
// there, and unknown in the gap between the two.
let other = TimeIntervalSequence::from_spans("other", vec![span(22, 25)])
    .with_observed(seen(20, 30));
let either = up.union(&other);
assert!(either.contains(23) && !either.is_observed(15));

// An event outside the extent grows it, since it proves the instant was seen.
let mut up = up;
up.insert(span(40, 45)).unwrap();
assert!(up.is_observed(42));
```

`with_observed` sets the extent and cuts the data to it, and
`StreamSystem::observe` narrows every member at once. Equality includes the
extent; `covers_same` does not.
