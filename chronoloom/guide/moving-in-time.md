# Moving an interval sequence in time

`transform` shifts each bound of every span independently: `alpha` moves the
lower bound, `beta` the upper, so `A[alpha, beta]` turns every span `[s, e)`
into `[s + alpha, e + beta)`. Widening an interval sequence asks "was this active *near*
here"; narrowing it asks "was this active for a solid stretch". Spans that meet
after widening are merged, and spans narrowed away to nothing disappear.

```rust
use chronoloom::{ObservationTime, TimeIntervalEvent, TimeIntervalSequence};

// Observed always, so that the instants around the spans are known inactive.
let alerts = TimeIntervalSequence::from_spans("alerts", vec![
    TimeIntervalEvent::span(0, 10).unwrap(),
    TimeIntervalEvent::span(14, 20).unwrap(),
])
.with_observation_time(ObservationTime::everything());

// Two ticks of slack on each side close the four-tick gap exactly.
let within_two = alerts.transform(-2, 2).unwrap();
let bounds: Vec<(i64, i64)> = within_two.iter().map(|s| s.bounds()).collect();
assert_eq!(bounds, [(-2, 22)]);

// Only stretches longer than six ticks have anything left after six ticks of
// lead-in, and the six-tick alert is gone entirely.
let sustained = alerts.transform(6, 0).unwrap();
let bounds: Vec<(i64, i64)> = sustained.iter().map(|s| s.bounds()).collect();
assert_eq!(bounds, [(6, 10)]);
```

Only the difference `alpha - beta` decides what happens structurally, so a call
either narrows spans and widens gaps, or the reverse — it can drop spans or
merge them, never both. It is a single pass, and the one operation that can fail:
a shift that pushes a bound outside the timestamp range returns
`IntervalError::BoundOverflow`.

The result's observation time (see [What was observed](what-was-observed.md)) holds every instant whose
answer the interval sequence decides. Its value at `t` reads the closed window from
`t - max(alpha, beta)` to `t - min(alpha, beta)`: widening is known where the
window holds an active instant or lies wholly inside the operand's observation time, and narrowing
where the window is wholly active or holds an instant known inactive.
