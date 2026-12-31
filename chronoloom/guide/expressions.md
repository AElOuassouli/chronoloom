# Expressions

An `Expression` describes a sequence as data: a tree of operators over named
leaves, such as `transform(a ∧ ¬b, 2, 5)`. Its leaves are names, bound to
data only when it is evaluated, so an expression is a value of its own: a
pattern over time that can be kept (saved, with its operators, behind the
`serde` feature), compared, printed and evaluated over any data that binds
its names. The `expression` module holds it.

## Writing an expression

`Expression::leaf(name)` is a leaf; `equals`, `less`, `greater`, `and`, `or`,
`!`, `shift(alpha)` and `transform(alpha, beta)` build on it, and
`Expression::state_active_between(start, end)` builds on two. An expression
prints in a stable notation, the one used throughout this chapter: the value
operators (`X > 10.0`) bind tighter than `¬`, which binds tighter than `∧`,
which binds tighter than `∨`, parentheses are written only where needed, and a
name that is not a plain identifier is written in double quotes.

```rust
use chronoloom::expression::{Causality, Expression, Shape};

let a = Expression::leaf("a");
let b = Expression::leaf("b");
let pattern = a.clone().and(!b.clone()).transform(2, 5);

assert_eq!(pattern.to_string(), "transform(a ∧ ¬b, 2, 5)");
assert_eq!(pattern.leaves(), ["a", "b"]);
assert_eq!(a.clone().or(b.clone()).and(Expression::leaf("door open")).to_string(), "(a ∨ b) ∧ \"door open\"");

// Chaining `and` on an `∧` adds an argument to it: one node, three arguments.
assert_eq!(a.clone().and(b).and(Expression::leaf("c")).to_string(), "a ∧ b ∧ c");

// Checked against the shape of each leaf, with no data.
assert_eq!(pattern.shape(|_| Some(Shape::Intervals)), Ok(Shape::Intervals));
assert_eq!(pattern.causality(), Causality::PastOnly);
assert_eq!(a.shift(-3).causality(), Causality::BoundedFuture(3));
```

## Operators

Everything in an expression is an `Operator`, a closed set of values that
users do not extend. Each declares its signature (the shapes of its arguments
to the shape of its result), its category and its causality:

| Operator | Notation | Signature | Category |
|---|---|---|---|
| `Equals { constant }` | `a = c` | points → points | value |
| `Less { constant }` | `a < c` | points → points | value |
| `Greater { constant }` | `a > c` | points → points | value |
| `Not` | `¬a` | intervals → intervals | set |
| `And` | `a ∧ b ∧ …` | intervals, … → intervals; points, … → points | set |
| `Or` | `a ∨ b ∨ …` | intervals, … → intervals; points, … → points | set |
| `Shift { alpha }` | `shift(a, alpha)` | points → points, intervals → intervals | time |
| `Transform { alpha, beta }` | `transform(a, alpha, beta)` | intervals → intervals | time |
| `StateActiveBetween` | `state_active_between(a, b)` | points, points → intervals | shape |

The categories are the four families of operators, named after what they
read: **value** operators read the values of points and never their time,
**time** operators read time and never values, **set** operators read a
sequence as a set (the instants an interval sequence covers), and **shape**
operators change the shape, such as points to intervals. The sections below
take them in that order: value, set, time, shape.

A **shape** is what a node gives: `Points(dtype)`, instants each with a value
of a dtype, or `Intervals`, the maximal spans over which something is true
(overlapping and touching intervals merge, and carry no value: coalescing, in
the temporal-database sense of Böhlen, Snodgrass and Soo, 1996).

### Value operators

Value operators are filters: `X > 10.0` keeps the points of `X`
whose value is above 10, values and order kept. Each compares by the natural
ordering of the dtype: `false < true`, integers and floats by their numeric
order, text lexicographically. Text compares by Unicode code point, the order
of Rust's `String`, not by a collation, so `"Z" < "a"`. For the value
operators a point sequence is a multiset of samples: every sample is kept,
equal duplicates at one instant included. A NaN is never `=`, `<` or `>` anything, so a
NaN point passes none of them. The constant must be of the dtype of the
points: `X > 30` over floats is refused when the expression is compiled, as
an operator the layer does not implement (comparing an integer with a float
is not implemented). A float constant always prints as a float, `10.0`, and a
text constant in double quotes:

```rust
use chronoloom::expression::{EvaluationError, EventBindings, Expression, ShapeError};
use chronoloom::{TimePointEvent, Value};

let temperature = Expression::leaf("temperature");
let moderate = temperature.clone().greater(5.0).and(temperature.clone().less(10.0));
assert_eq!(moderate.to_string(), "temperature > 5.0 ∧ temperature < 10.0");
assert_eq!(Expression::leaf("motion").equals("start").to_string(), "motion = \"start\"");

let bindings = EventBindings::new().points(
    "temperature",
    [TimePointEvent::new(0, 4.0), TimePointEvent::new(2, 12.0), TimePointEvent::new(4, f64::NAN)],
);
let hot = temperature.clone().greater(10.0).evaluate(&bindings).unwrap();
assert_eq!(hot.as_points(), Some(&[TimePointEvent::new(2, Value::from(12.0))][..]));

// An integer constant over points of floats is not implemented.
let error = temperature.greater(30).evaluate(&bindings).unwrap_err();
assert!(matches!(&error, EvaluationError::Shape(errors) if matches!(&errors[..], [ShapeError::NotImplemented { .. }])));
```

### Set operators

Set operators read a sequence as an attribute present or absent at
each instant: `a ∧ b` is present where both are, `a ∨ b` where either is, and
the value there is the set of the values present. Over intervals that set is
always `{true}`, so `∧` is the intersection and `∨` the union. Over points,
all of one dtype, `∧` gives a point at each instant where every argument has
one and `∨` where any argument has one, with the value present there; two
values are the same when equal, a float compared by its bits, so a NaN sample
is the same as itself. A point carries one value, so where two or more values
are present at an instant of the result (two sequences differing at a shared
instant, `shift(X, 1) ∧ X`), evaluation fails with
`EvaluationError::SeveralValues`, naming the operator and the first such
instant, rather than drop one: points holding a set of values are not
implemented. So for `∧` and `∨` a point sequence is a set, one point per
instant, where the value operators read it as a multiset of samples: equal
duplicates at one instant become one point, and `X ∨ X` can differ from `X`.
`¬` takes intervals only, since the instants where a point sequence is absent
are not a point sequence.

The comparisons beyond `=`, `<` and `>` are built from them and the set
operators, so an expression shows what they stand for: `less_or_equal(c)` is
`X < c ∨ X = c`, `greater_or_equal(c)` is `X > c ∨ X = c`, `not_equals(c)` is
`X < c ∨ X > c` (a NaN is not `≠` either), `within(low, high)` is
`(X > low ∨ X = low) ∧ X < high`, and `is_in(values)` is
`X = a ∨ X = b ∨ …`, or `None` for no value. Since they expand to `∧` and `∨`
over the same leaf, a point sequence holding two different values at one
instant is refused (`EvaluationError::SeveralValues`), even when both values
satisfy the comparison, where a value operator alone (`>` for both) keeps
every point that satisfies it. For the same reason the builders other than
`is_in` of one value, which is `X = a` alone, deduplicate equal samples at one
instant:

```rust
use chronoloom::expression::{EvaluationError, EventBindings, Expression};
use chronoloom::{TimePointEvent, Value};

let temperature = Expression::leaf("temperature");
let moderate = temperature.clone().within(5.0, 10.0);
assert_eq!(moderate.to_string(), "(temperature > 5.0 ∨ temperature = 5.0) ∧ temperature < 10.0");
assert_eq!(temperature.clone().is_in([1.0, 2.0]).unwrap().to_string(), "temperature = 1.0 ∨ temperature = 2.0");
assert_eq!(temperature.clone().is_in(Vec::<f64>::new()), None);

let bindings = EventBindings::new().points(
    "temperature",
    [TimePointEvent::new(0, 4.0), TimePointEvent::new(2, 5.0), TimePointEvent::new(4, 10.0)],
);
let kept = moderate.evaluate(&bindings).unwrap();
assert_eq!(kept.as_points(), Some(&[TimePointEvent::new(2, Value::from(5.0))][..]));

// Two values at one instant: 4.0 now, and 5.0 moved back from instant 2.
let error = temperature.clone().shift(-2).or(temperature.clone()).evaluate(&bindings).unwrap_err();
assert!(matches!(error, EvaluationError::SeveralValues { timestamp: 0, .. }));

// 6.0 and 8.0 at instant 1: both are within [5, 10), yet `within` refuses them.
let both = EventBindings::new().points("temperature", [TimePointEvent::new(1, 6.0), TimePointEvent::new(1, 8.0)]);
let error = moderate.evaluate(&both).unwrap_err();
assert!(matches!(error, EvaluationError::SeveralValues { timestamp: 1, .. }));
assert_eq!(temperature.greater(5.0).evaluate(&both).unwrap().as_points().map(<[_]>::len), Some(2));
```

### Time operators

`shift(alpha)` moves everything by `alpha`; `transform(alpha, beta)` moves the
start of each interval by `alpha` and its end by `beta`, and drops an interval
whose bounds cross. A point has a single instant, so `transform` takes
intervals only.

Instant by instant, over integer ticks, `transform(p, alpha, beta)` holds at
`t` when, for `alpha ≤ beta`, some instant of `[t − beta, t − alpha]` holds in
`p`, and, for `alpha > beta`, when every instant of `[t − alpha, t − beta]`
does. That is the bounded temporal operator of signal temporal logic (Maler
and Ničković, FORMATS 2004):

| Temporal logic, `0 ≤ a ≤ b` | Expression |
|---|---|
| eventually within `[a, b]` | `transform(p, −b, −a)` |
| once within `[a, b]` | `transform(p, a, b)` |
| always within `[a, b]`, `a < b` | `transform(p, −a, −b)` |
| historically within `[a, b]`, `a < b` | `transform(p, b, a)` |

At the ends of the range, an interval bound at `i64::MIN` or `i64::MAX` means
"without end" and stays where it is, and any other bound saturates, so a
finite bound moved past an end becomes "without end". A point at an end moves
with a saturating add.

### Shape operators

`state_active_between(start, end)`, the one shape operator, turns two point
sequences, of any dtypes, possibly different, into the interval sequence
active from a start to the next end. The two are walked one instant at a
time. A start opens a span when none is open; an end closes the open one,
giving `[from, t)`, or `[t, t + 1)` when it closes at the instant the span
opened. Spans are `[Ts, Te)`, active from the start and no longer at the end,
where the Event Calculus uses `(Ts, Te]`. Starts while a span is open and ends while none is are ignored, and
values are never read. At an instant holding both a start and an end, the
start is read first when no span is open, giving `[t, t + 1)`, and the end
first when one is: the open span closes and a new one opens at that instant.
So back-to-back episodes merge: starts at 1 and 4 with ends at 4 and 8 give
`[1, 8)`. The result is a set of instants, so episode boundaries are not
kept: `[4, 5)` and `[5, 7)` merge into `[4, 7)`. A span still open after the
last point is dropped, since open intervals are not produced, and a start at
`i64::MAX` covers no instant, so it opens nothing. Reading one sequence twice
is the typical use; reading it twice unfiltered, `state_active_between(X, X)`,
gives `[t, t + 1)` at each instant of `X`:

```rust
use chronoloom::expression::{EventBindings, Expression};
use chronoloom::{TimeIntervalEvent, TimePointEvent};

let motion = Expression::leaf("motion");
let moving = Expression::state_active_between(
    motion.clone().equals("start"),
    motion.clone().equals("end"),
);
assert_eq!(moving.to_string(), "state_active_between(motion = \"start\", motion = \"end\")");

// The start at 3 comes while open, the end at 7 while closed, and the start
// at 9 is never closed.
let bindings = EventBindings::new().points(
    "motion",
    [(1, "start"), (3, "start"), (5, "end"), (7, "end"), (9, "start")]
        .map(|(at, value)| TimePointEvent::new(at, String::from(value))),
);
let spans = moving.evaluate(&bindings).unwrap();
assert_eq!(spans.as_intervals(), Some(&[TimeIntervalEvent::span(1, 5)?][..]));

let each = Expression::state_active_between(motion.clone(), motion).evaluate(&bindings).unwrap();
assert_eq!(each.as_intervals().map(|spans| spans.len()), Some(5));
# Ok::<(), chronoloom::primitives::IntervalError>(())
```

### Causality

Causality says how far past an instant an operator reads to decide it: the
value and set operators read nothing after it, `shift(a, -3)` reads 3 ticks
ahead, `transform(alpha, beta)` reads `-min(alpha, beta)` ahead when that is
positive, and `state_active_between` reads an unbounded future, since a span
holds at an instant only when an end comes after. Over an expression the
lookaheads add along each path to a leaf, each operator counting a negative
lookahead as zero, so the result is an upper bound: `shift(shift(a, -3), 5)`
reads only the past, and reports 3 ticks ahead. Nothing reads causality yet;
it is declared for a live mode.

### Derived operators

Some later operators will be derived (the Allen relations, holding for a
minimum duration): they will keep their name in an expression and expand into
other operators before evaluation, through `Operator::expand`. None exists
yet, so `expand` gives `None` for every operator.

### Trees that do not fit

A tree whose shapes do not fit is refused before anything is evaluated, with
every error listed, each naming its node:

```rust
use chronoloom::expression::{Expression, Shape, ShapeError};
use chronoloom::DType;

let shape_of = |name: &str| match name {
    "p" => Some(Shape::Points(DType::Float)),
    "a" => Some(Shape::Intervals),
    _ => None,
};
let wrong = Expression::leaf("p").and(Expression::leaf("a"))
    .or(Expression::leaf("p").transform(1, 2));

let errors = wrong.shape(shape_of).unwrap_err();
assert_eq!(errors.len(), 2);
assert!(matches!(&errors[0], ShapeError::WrongShape { node, .. } if node == "p ∧ a"));
assert_eq!(errors[1].to_string(), "`transform(p, 1, 2)`: the operator does not take points of float");
```

## Evaluating

The same expression is evaluated by two engines, which differ only in what a
leaf names; one method, `Expression::evaluate`, runs it on either, given the
bindings of that engine. Asking and building are the same evaluation: the
result is returned, and a yes or no question is whether it is empty.

- **Over events**, `EventBindings` binds each name to a list of intervals or
  of points, and `evaluate` gives an `EventList`: the maximal intervals, or
  points sorted by time.
- **Over sequences**, `SequenceBindings` reads each name as the label of a
  `Sequence` in a collection, no system needed, and `evaluate` gives a
  sequence labelled with the expression written out. `StreamSystem::evaluate`
  does the same over the system's streams, which it only reads.

```rust
use chronoloom::expression::{
    EvaluationError, EventBindings, Expression, SequenceBindings, ShapeError,
};
use chronoloom::{Sequence, StreamSystem, TimeIntervalEvent, TimeIntervalSequence};

let pattern = Expression::leaf("a").and(!Expression::leaf("b")).shift(1);
let expected = [TimeIntervalEvent::span(1, 5).unwrap(), TimeIntervalEvent::span(7, 11).unwrap()];

// Over events.
let bindings = EventBindings::new()
    .intervals("a", [TimeIntervalEvent::span(0, 10).unwrap()])
    .intervals("b", [TimeIntervalEvent::span(4, 6).unwrap()]);
let events = pattern.evaluate(&bindings).unwrap();
assert_eq!(events.as_intervals(), Some(&expected[..]));

// Over sequences: the same intervals, under the expression written out.
let a = TimeIntervalSequence::from_spans("a", vec![TimeIntervalEvent::span(0, 10).unwrap()]);
let b = TimeIntervalSequence::from_spans("b", vec![TimeIntervalEvent::span(4, 6).unwrap()]);
let (a, b) = (Sequence::from(a), Sequence::from(b));
let sequences = SequenceBindings::new([&a, &b]).unwrap();
let result = pattern.evaluate(&sequences).unwrap();
assert_eq!(result.label(), "shift(a ∧ ¬b, 1)");
assert_eq!(result.as_time_interval().unwrap().as_slice(), expected);

// Over the streams of a system: the same result.
let mut room = StreamSystem::batch();
room.insert_stream(a.clone()).unwrap();
room.insert_stream(b.clone()).unwrap();
assert_eq!(room.evaluate(&pattern), Ok(result));

// Streams no sequence is labelled with: every one is listed.
let unknown = |name: &str| ShapeError::UnknownStream { name: name.to_owned() };
assert_eq!(
    Expression::leaf("a").and(Expression::leaf("c")).and(Expression::leaf("d")).evaluate(&sequences),
    Err(EvaluationError::Shape(vec![unknown("c"), unknown("d")])),
);
```

A stream the bindings do not know is `ShapeError::UnknownStream`, on either
engine, and `evaluate` lists every one of them, inside
`EvaluationError::Shape`, before evaluating anything: each name once, in
order of first appearance, so `(x ∧ y) ∨ x` lists `x`, then `y`. Over
sequences, two sequences with the same label are refused
(`EvaluationError::DuplicateLabel`, from `SequenceBindings::new`), and so is
an operator given an interval sequence with an open span (`EvaluationError::Operator`,
holding `OperatorError::OpenInterval` with its label).

## Rules of this first version

- **Two-valued**: an instant is in the result or it is not. The operators
  read the spans only and ignore the observation time, so `¬a` covers every
  instant outside `a`'s spans, observed or not, over the whole range
  `[i64::MIN, i64::MAX)`. A result sequence, empty or not, is observed over
  that whole range, `ObservationTime::everything()`, since nothing in it is
  unknown, and has no unit; a leaf returned on its own keeps its own
  observation time. The sequence methods `union`, `intersection`,
  `complement` and `transform`, three-valued over the observation time, are
  unchanged beside them, and so agree with the operators on two results: the
  `complement()` of `a ∧ b` has the spans of `¬(a ∧ b)`. A result combined
  with a leaf can differ where the leaf has unknown instants: the methods
  keep them unknown, the operators read them inactive. The `duration()` of a
  result's observation time saturates at `i64::MAX`, so a ratio over a
  result needs a window of your own.
- **Normalized input**: an operator reads its intervals as the instants they
  cover, so `transform` moves the ends of the maximal intervals: `[0, 5)` and
  `[5, 10)` are the one interval `[0, 10)`.
- **Bounds**: a bound at `i64::MIN` or `i64::MAX` stays where it is, read as
  "without end", and any other saturates, so no operator fails on a bound.

Since a result is observed everywhere, `StreamSystem::insert_stream` given
it as it is widens every stream of the system to the whole range: instants
nobody recorded then read known inactive, and an open span is stored up to
`i64::MAX`. Narrow the result to your own window first, with
`Sequence::with_observation_time`, or let `StreamSystem::derive` do it (see
[Deriving streams](#deriving-streams)):

```rust
use std::collections::BTreeMap;

use chronoloom::expression::Expression;
use chronoloom::{Event, ObservationTime, StreamSystem, TimeIntervalSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimeIntervalSequence::new("a")).unwrap();
room.insert_stream(TimeIntervalSequence::new("b")).unwrap();
room.record_batch(BTreeMap::from([
    ("a".to_owned(), vec![Event::Interval { start: 0, end: Some(10) }]),
    ("b".to_owned(), vec![Event::Interval { start: 5, end: Some(30) }]),
])).unwrap();
let window = ObservationTime::new(0, 100).unwrap();
room.set_observation_time(window).unwrap();

let both = room.evaluate(&Expression::leaf("a").and(Expression::leaf("b"))).unwrap();
assert_eq!(both.observation_time(), Some(ObservationTime::everything()));

// Inserted as it is, it would widen the room to the whole range.
let mut widened = room.clone();
widened.insert_stream(both.clone()).unwrap();
assert_eq!(widened.observation_time(), Some(ObservationTime::everything()));

// Narrowed to the room's window first, the room keeps its own.
room.insert_stream(both.with_observation_time(window)).unwrap();
assert_eq!(room.observation_time(), Some(window));
```

The operators of each engine, but the value operators, are also public on
their own: `primitives::interval::operators` and
`primitives::time_point::operators` over lists of events,
`sequences::interval::operators` and `sequences::time_point::operators` over
sequences, each taking the label of its result.

## Several expressions at once

An expression is always evaluated through a `Graph`. `Graph::compile` takes
named expressions and a layer (`EventBindings`, or `SequenceBindings` over a
collection of sequences), checks every tree against it and lists every error,
then gives nodes in topological order, each leaf name one node read once.
`Graph::evaluate` evaluates each node once and returns the outputs by name;
over sequences, each output is labelled with its name. A graph may be
evaluated at another layer than the one it was compiled for, such as other
bindings of the same names; it then stops at the first leaf that layer does
not bind (`EvaluationError::UnknownStream`) or binds to another shape
(`EvaluationError::LeafShape`). `Graph::to_dot` writes the graph in
Graphviz's DOT text, to view with any DOT viewer (`dot -Tsvg graph.dot`).

```rust
use chronoloom::expression::{EventBindings, Expression, Graph};
use chronoloom::TimeIntervalEvent;

let bindings = EventBindings::new()
    .intervals("a", [TimeIntervalEvent::span(0, 10).unwrap()])
    .intervals("b", [TimeIntervalEvent::span(4, 6).unwrap()]);
let outside = Expression::leaf("a").and(!Expression::leaf("b"));

let graph = Graph::compile(
    [
        ("pieces".to_owned(), outside.clone()),
        ("later".to_owned(), outside.transform(1, 3)),
    ],
    &bindings,
).unwrap();
let outputs = graph.evaluate(&bindings).unwrap();

assert_eq!(outputs[0].0, "pieces");
assert_eq!(outputs[0].1.as_intervals().unwrap().len(), 2);
assert_eq!(outputs[1].1.as_intervals(), Some(&[TimeIntervalEvent::span(1, 13).unwrap()][..]));
assert!(graph.to_dot().starts_with("digraph {"));
```

A subexpression written twice is still two nodes, evaluated twice; sharing it
is a change to compiling alone, not to the engines.

## Deriving streams

`StreamSystem::derive` takes named expressions, compiles them into one graph
over the system's streams, evaluates it, and inserts every result as a stream
under its name, narrowed to the system's observation time with
`Sequence::with_observation_time`, so the system keeps its own. A system
observed over no instant gives each result empty and observed over no
instant. The outputs read the streams the system held before the call: an
output does not read another output's result. It is all or nothing: a name a
stream already carries (`DeriveError::Duplicate`), a name given twice, or any
error of compiling or evaluating (`DeriveError::Evaluation`) leaves the system
as it was. It runs once: nothing is re-evaluated as data arrives.

A derived stream is labelled observed over the system's observation time,
even where its expression read instants outside it (`shift(X, -5)` near the
end, or the sequence `transform`) or a `state_active_between` span is still
open (the unclosed tail is dropped); there it reads as inactive, not unknown.
The operators are two-valued: propagating what is unknown through them, a
three-valued propagation, is not implemented.

```rust
use std::collections::BTreeMap;

use chronoloom::expression::Expression;
use chronoloom::{DeriveError, Event, ObservationTime, StreamSystem, TimeIntervalSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimeIntervalSequence::new("a")).unwrap();
room.insert_stream(TimeIntervalSequence::new("b")).unwrap();
room.record_batch(BTreeMap::from([
    ("a".to_owned(), vec![Event::Interval { start: 0, end: Some(10) }]),
    ("b".to_owned(), vec![Event::Interval { start: 5, end: Some(30) }]),
])).unwrap();
let window = ObservationTime::new(0, 100).unwrap();
room.set_observation_time(window).unwrap();

room.derive([
    ("both".to_owned(), Expression::leaf("a").and(Expression::leaf("b"))),
    ("not a".to_owned(), !Expression::leaf("a")),
]).unwrap();
assert_eq!(room.intervals("both").unwrap()[0].bounds(), (5, 10));
// `¬a` is cut to the room's window, which is unchanged.
assert_eq!(room.intervals("not a").unwrap()[0].bounds(), (10, 100));
assert_eq!(room.observation_time(), Some(window));

// A name already taken changes nothing.
let before = room.clone();
assert_eq!(
    room.derive([("both".to_owned(), Expression::leaf("b"))]),
    Err(DeriveError::Duplicate { label: "both".to_owned() })
);
assert_eq!(room, before);
```

The `processing` example, in `examples/processing.rs`, derives four streams
from motion and temperature readings and prints each with its notation, its
JSON form and its points or spans: `cargo run --features serde --example
processing`.
