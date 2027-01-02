# chronoloom

Set algebra over time points and intervals, in a small Rust library with no
dependencies unless you ask for the optional `serde`, `json-schema`
or `parquet` feature. Events become interval sequences, which combine with set
operations, and expressions describe new sequences as data.

The library is three layers, each usable on its own and each built on the one
beneath it:

- **Primitives**: events at an instant or over a span, and values of a few
  basic types. Two intervals intersect or unite with no sequence around them.
- **Sequences**: a point sequence or an interval sequence, under a label,
  with the instants it was observed over, so that "inactive" and "unknown"
  differ. Interval sequences combine with set operations, and a sequence
  records events all or nothing.
- **Stream systems**: a `StreamSystem` holds sequences under their labels as
  one dataset, and records events into them by label.

Over any of the first two layers, an `Expression` is a tree of operators
over named leaves (`transform(a ∧ ¬b, 2, 5)`), evaluated over events or over
sequences, a stream system's included. Behind the `serde` feature, the
descriptions of sequences and systems, their configuration without the data,
save and load; the data goes in and out in chunks of events through `io`.
Behind the `parquet` feature, both are saved together in Parquet files.

Intervals are **half-open**: `start` is included, `end` is excluded. Two
intervals that merely touch (`[0, 5)` and `[5, 9)`) therefore share no instant.

The guide follows the layers: [primitives](primitives.md);
[sequences](sequences.md), [set algebra](set-algebra.md),
[moving an interval sequence in time](moving-in-time.md),
[what was observed](what-was-observed.md) (and the datasets a stream system
describes), [open spans](open-spans.md) and
[recording events](recording-events.md); [stream systems](stream-systems.md);
then [expressions](expressions.md) and
[saving and loading](saving-and-loading.md). What the library does not do yet
is in [not here yet](not-here-yet.md), with the modes of a stream system.

The [project site](https://aelouassouli.github.io/chronoloom/) publishes
the [guide](https://aelouassouli.github.io/chronoloom/guide/)'s chapters on
primitives, sequences and stream systems, with
[Concepts](https://aelouassouli.github.io/chronoloom/concepts/) that introduce
the basic concepts (primitives and events, with time, sequences and the stream
system); the other chapters are read here. The site's home page draws the
`home` example as a figure, and the API reference of the latest release is
linked on docs.rs. The [`overview` example](https://aelouassouli.github.io/chronoloom/examples/overview/),
shown on the site as released, runs with `cargo run --example overview`: a system of two point sequences and
two interval sequences recorded in one batch, then the instants the room ran with its
door shut, read as active, inactive and unknown.
