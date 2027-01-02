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

Over those layers, an **expression** is a tree of operators over named leaves,
such as `transform(a ∧ ¬b, 2, 5)` or
`state_active_between(motion = "start", motion = "end")`: a value of its own,
written out in a stable notation and evaluated over events or over sequences.
Its operators select points by their value, combine sequences as sets, move
them in time and turn points into intervals, and a stream system derives new
streams from its own with them.
The description of a sequence or a system, its configuration without its data,
saves and loads behind the `serde` feature, and the data goes in and out in
chunks of events through the `io` module.

Intervals are **half-open**: `start` is included and `end` excluded, so
`[0, 5)` and `[5, 9)` touch and share no instant.

```rust
use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

let running = TimeIntervalSequence::from_spans("running", vec![
    TimeIntervalEvent::span(0, 10).unwrap(),
    TimeIntervalEvent::span(20, 30).unwrap(),
]);
let watched = TimeIntervalSequence::from_spans("watched", vec![
    TimeIntervalEvent::span(5, 25).unwrap(),
]);

let both = running.intersection(&watched);
let bounds: Vec<(i64, i64)> = both.iter().map(|span| span.bounds()).collect();
assert_eq!(bounds, [(5, 10), (20, 25)]);
assert_eq!(both.label(), "running ∩ watched");
```

## Saving to files

With the `parquet` feature (`cargo add chronoloom --features parquet`),
sequences and systems are saved to Parquet files, and load back equal:

- `io::parquet::save_sequence` writes one sequence to one file;
- `io::parquet::save_sequences` writes several to a folder, with a file for each;
- `io::parquet::save_system` writes a system to a folder, with a file for each
  stream and the system's description in `description.json`.

`io::parquet::load_sequence`, `io::parquet::load_sequences` and
`io::parquet::load_system` read them back.

```rust
use chronoloom::{io, StreamSystem, TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("temperature", vec![
    TimePointEvent::new(3, 21.5),
    TimePointEvent::new(9, 22.0),
])).unwrap();

let folder = std::env::temp_dir().join(format!("chronoloom-room-{}", std::process::id()));
io::parquet::save_system(&room, &folder).unwrap(); // description.json, temperature.parquet
assert_eq!(io::parquet::load_system(&folder).unwrap(), room);
std::fs::remove_dir_all(&folder).unwrap();
```

Each stream file is an ordinary Parquet file, which pandas, polars and pyarrow
read: a `timestamp` and a `value` column for points, a `start` and an `end`
column for intervals. The guide's chapter on
[saving and loading](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/guide/saving-and-loading.md)
describes the files.

## Documentation

- The [guide](https://aelouassouli.github.io/chronoloom/guide/) walks through
  the library's primitives, sequences and stream system. The full guide, with
  the parts still being reworked, is in the
  [repository](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/guide/).
- The guide's [Concepts](https://aelouassouli.github.io/chronoloom/concepts/)
  introduce the basic concepts: primitives and events (with time), sequences
  and the stream system.
- The Rust API is on [docs.rs](https://docs.rs/chronoloom).
- The [`overview` example](https://aelouassouli.github.io/chronoloom/examples/overview/), on the
  site as released, runs with `cargo run --example overview`.
- The [`processing` example](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/examples/processing.rs)
  derives streams with expressions and prints them; it runs with
  `cargo run --features serde --example processing`.
- The [`files` example](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/examples/files.rs)
  saves a system to Parquet files and loads it back; it runs with
  `cargo run --features parquet --example files`.

## Python

Python bindings are published separately as
[`chronoloompy`](https://pypi.org/project/chronoloompy/), an API over this
crate that keeps data in Rust memory and hands Python zero-copy NumPy views of
it.

## Development

This crate must never depend on pyo3 — that is what makes it usable from any
Rust project — and with default features it depends on nothing at all.

Every `rust` block in this file and in the guide is compiled and run by
`cargo test --all-features`. A plain `cargo test` leaves out this file, which
needs the `parquet` feature, and the guide's chapter on saving and loading,
which needs `serde`.

## License

MIT — see
[LICENSE](https://github.com/AElOuassouli/chronoloom/blob/main/chronoloom/LICENSE).
