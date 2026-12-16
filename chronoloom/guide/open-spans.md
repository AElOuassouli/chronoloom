# Open spans

An interval sequence can also be fed as things happen: `start_at(t)` opens a new last
span at `t`, and `end_at(t)` closes it. Starts and ends arrive in time order: a
start is refused while a span is open (`IntervalError::AfterOpenSpan`) or
before the end of the last span (`IntervalError::StartBeforeLastEnd`), and an
end is refused when no span is open or when it is not after the instant the
span was opened (`IntervalError::NoOpenSpan`). A start at the end of the last
span re-opens it: the two read as one span, as touching spans merge, but an end
must still come after the re-opening start, so the span recorded before it is
never cut.

The open span is *ongoing*: it has started and its end is not known yet.
Openness belongs to the interval sequence (`is_open`, `open_start`), not to a span: a
`TimeIntervalEvent` always has both bounds, and one ending at `i64::MAX` is an
ordinary span covered until the end of time. Two interval sequences are equal only when
both are closed or both are open since the same instant.

## What an open span covers

The open span is known only where the interval sequence was observed. It covers the
observation time `T_obs = [t_start, t_end)` from its start on, so its stored
part stops at `t_end` and `active_duration` counts it up to there. A start adds
its own instant to the observation time, and nothing after it: on a new
interval sequence, the open span is known at its start only, and unknown after. Moving
`t_end` later, with `with_observation_time`, extends the open span to the new
end. An open span known over no instant would say nothing, so an open
interval sequence always has an observation time holding the instant the span was
opened on. Narrowing the observation time (`observe`, `slice`,
`with_observation_time`) keeps the span open while it holds an instant from
that one, opened at `t_start` when that is later; narrowed to end at or before
it, the interval sequence is closed, its observed spans kept.

```rust
use chronoloom::{ObservationTime, TimeIntervalSequence};

let mut door = TimeIntervalSequence::new("door");
door.start_at(10).unwrap();
// Active at 10, unknown after it.
assert!(door.contains(10) && door.is_observed(10));
assert!(!door.is_observed(11));

// Observed up to 60 after all: the open span reaches it.
let door = door.with_observation_time(ObservationTime::new(0, 60).unwrap());
assert!(door.is_open());
assert_eq!(door[0].bounds(), (10, 60));
```

While the span is open, `insert` refuses a span ending after the instant it was
opened: `IntervalError::StartBeforeLastEnd` for a span starting at or before
that instant, `IntervalError::AfterOpenSpan` after it. `extend`, which cannot
fail, skips the spans `insert` refuses. Closing the span with `end_at`, even
past the observation time, grows the observation time to the end and gives
the interval sequence inserting the whole span gives, observation time included.

```rust
use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let observed = ObservationTime::new(0, 100).unwrap();

let mut uptime = TimeIntervalSequence::new("uptime").with_observation_time(observed);
uptime.start_at(0).unwrap();
uptime.end_at(5).unwrap();
uptime.start_at(20).unwrap();

// Open, known active up to the end of what was observed, unknown after it.
assert!(uptime.is_open());
assert_eq!(uptime[1].bounds(), (20, 100));
assert_eq!(uptime.active_duration(), 85);
assert!(!uptime.is_observed(150));

// Nothing can start once the last span is open.
assert!(uptime.insert(span(30, 40)).is_err());

// The same interval sequence as the whole spans, once the open one ends.
uptime.end_at(130).unwrap();
let mut whole = TimeIntervalSequence::new("uptime").with_observation_time(observed);
whole.insert(span(0, 5)).unwrap();
whole.insert(span(20, 130)).unwrap();
assert_eq!(uptime, whole);

// An end with no span open is refused.
assert!(uptime.end_at(140).is_err());
```

## Set operations

The set operations carry openness through: a result is open when it is ongoing
because an operand is. A union is open when an operand is open and neither is
known active to the end of time; an intersection when both are open, or one is
open and the other known active to the end of time; a difference or a symmetric
difference when the open operand is set against one known inactive to the end
of time. Closing a derived open span keeps what the closed spans of its operands
give after it; where that would leave a span apart from the open one, the result
is closed instead. A derived open span may start later than its operands' and
cannot be closed before its own start. Openness is decided operation by
operation, so two expressions with the same spans and observation time may
differ in it.
`complement` and `transform` give closed interval sequences: the complement of an open
span is inactive until an end not known yet and unknown after it, which no open
span says.

```rust
use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

let span = |start, end| TimeIntervalEvent::span(start, end).unwrap();
let observed = ObservationTime::new(0, 100).unwrap();

let mut uptime = TimeIntervalSequence::new("uptime").with_observation_time(observed);
uptime.start_at(20).unwrap();
let checks = TimeIntervalSequence::from_spans("checks", vec![span(15, 25)])
    .with_observation_time(observed);

// Ongoing because `uptime` is, and from 15, where `checks` joins it. Closing it
// keeps what `checks` covers past the end.
let mut either = uptime.union(&checks);
assert_eq!(either.open_start(), Some(15));
either.end_at(22).unwrap();
assert_eq!(either[0].bounds(), (15, 25));

// The complement is closed.
assert!(!uptime.complement().is_open());
```
