# Unreleased

## Added

- `DType`, the type of a value as data (`Bool`, `Integer`, `Float`, `Text`,
  for `bool`, `i64`, `f64` and `String`), in modules `primitives` and
  `sequences` and at the crate root, the same type everywhere:
  `PointValue::DTYPE` for a value type, `Value::dtype()` for a value,
  `Sequence::dtype()` for a sequence (`None` for an interval sequence), and the dtype of
  an expression's `Shape::Points`. It is `#[non_exhaustive]`, so more dtypes
  can be added without a breaking change.
- `Value`, a value of any dtype (`Bool(bool)`, `Integer(i64)`, `Float(f64)`,
  `Text(String)`), with `dtype()`, `From` a `bool`, `i64`, `f64`, `String` or
  `&str`, and `TryFrom` back to those types, failing with `ValueTypeError`
  (`expected` and `found` dtypes). With `serde`, a value is saved as its
  dtype name holding the value (`{"float": 21.5}`); a float that is not finite
  is written as `serde` writes an `f64`, which `serde_json` writes as `null`.
- `Event`, an event of either shape: `Point(TimePointEvent<Value>)`, or
  `Interval { start, end }` whose `end` is `None` while the interval is not
  closed. Plain data, not validated.
- `Temporal`, the `start()` and `end()` of any event, implemented by
  `TimePointEvent` (its instant for both), `TimeIntervalEvent` and `Event`.
- `Value`, `ValueTypeError`, `Event`, `Temporal`, `DType` and `PointValue` are
  in module `primitives` and at the crate root; `Sequence` is in `sequences`,
  and `Sequence` and `PointValue` are also in `stream_system`.
- Every sequence stores a `label`, a plain string that is its identity, and the
  constructors take it first. `set_label(label)` replaces it, on
  `TimePointSequence`, `TimeIntervalSequence` and, now public, `Sequence`.
  `label()` on the three types now returns the stored `&str` rather than an
  owned `String` (a breaking change). Set operations, `complement` and
  `transform` give their result a default label written out of their
  operands' labels: `A ∪ B`, `A ∩ B`, `A \ B`, `A △ B`, `¬A` and
  `A[alpha, beta]` (`A` for `[0, 0]`). An operand is written in parentheses
  when its label holds a space outside parentheses and square brackets, or
  when its brackets are unbalanced; a transformed complement is written
  `(¬A)[1, 2]`, and transforms are not folded: `A[1, 2][3, 4]`.
- `Unit`, the unit a sequence names: `Seconds` or `Milliseconds`, the unit
  of the values of a point sequence and a statement the caller attaches to a
  interval sequence, never the unit of the instants. Every `TimePointSequence`,
  `TimeIntervalSequence` and `Sequence` carries an optional one, `None` from
  every constructor, read with `unit()` and replaced with `set_unit(unit)`.
  The set operations keep it when both operands have the same one, and give
  none otherwise; every other operation keeps it. Equality includes it;
  `covers_same` does not. Nothing converts between units.
- A sequence records `Event`s alone, all or nothing:
  `Sequence::record_event(event)` and `Sequence::record_batch(events)`. Every
  event's shape and dtype are checked first, then an interval sequence's intervals in
  time order (by start, and at one start an interval not closed before one with
  an end); nothing changes on any error. An interval not closed and closed
  intervals at the same start, in one batch, are a span open since that start
  with what they span recorded across it, up to the furthest end, whatever
  their order: `{5, None}` and `{5, Some(8)}` give a span open since 5 that
  holds `[5, 8)` whatever its end, while `{5, Some(8)}` alone is the closed
  span `[5, 8)`, or closes a span an earlier batch opened at 5. Points go in
  through one `Extend`, so a batch of in-order points costs no sort. The refusal is a `SequenceError`:
  `ShapeMismatch`, `DTypeMismatch { expected, found }` (two `DType`s, printed
  as `the sequence holds float values, not text`), or
  `Interval(IntervalError)`, naming the first instant in time order that fails.
- `TimeIntervalSequence::record_interval(start, end)`: `end` `None` opens a span
  as `start_at`, an end for the span open since `start` closes it as `end_at`,
  and any other end inserts the whole span as `insert`.
- `ObservationTime`, the observation time of a sequence,
  `T_obs = [t_start, t_end)`: the instants it was observed over, one
  half-open span with `start < end`. `ObservationTime::new(start, end)`
  refuses `start >= end` (`IntervalError::EndNotAfterStart`),
  `ObservationTime::everything()` is `[i64::MIN, i64::MAX)`, and `start()`,
  `end()`, `duration()` (`end - start`, saturating at `i64::MAX`) and
  `contains(t)` read it. Every `TimeIntervalSequence` and `TimePointSequence`
  carries an `Option<ObservationTime>`, read with `observation_time()` and
  `is_observed(t)`; equality includes it, `covers_same` does not.
  - A new sequence is observed over no instant (`None`), and its observation
    time grows from its data to their hull: `from_spans` and `from_events`
    give the smallest span holding their data, and inserting an event outside
    it grows it to the span holding both, so the instants between are known
    inactive. A point at `t` adds `[t, t + 1)`, a span adds itself and a start
    its own instant, so points at 2 and 7 are observed over `[2, 8)`, for 6
    ticks. "Known inactive" is provisional: an event recorded late inside the
    observation time turns its instant active. A sequence is therefore unknown before its first event
    and after its last one, and two sequences built apart are observed
    together only where their data overlaps:
    `with_observation_time(ObservationTime::everything())` says "observed
    always".
  - `with_observation_time(observation_time)` sets it and
    `observe(&observation_time)` narrows it, both cutting the data to it.
  - A point at `i64::MAX`, which no observation time covers, adds nothing: it
    is kept when inserted and when the observation time widens, and dropped by
    `with_observation_time` and `observe`, and by a `slice` that does not
    reach `i64::MAX`.
- The set operations and `transform` of `TimeIntervalSequence` are
  three-valued: an instant is active, inactive or unknown, and the
  observation time says where it is known. The result of `∪ ∩ \ △` is
  observed where both operands are, its spans cut there (weak Kleene, or
  Bochvar's, logic: `unknown ∨ true` is unknown), and a `transform` where the
  whole window each instant reads is.
  `TimeIntervalSequence::complement` is the observed instants that are not
  active, over the same observation time, labelled `¬A`.
- `slice(range)` on `TimePointSequence`, `TimeIntervalSequence`, `Sequence` and
  `StreamSystem`: the data and observation time inside the range, with
  labels kept. A reversed range gives an empty, unobserved result.
- Interval sequences fed as things happen: `TimeIntervalSequence::start_at(t)` opens a
  new last span and `end_at(t)` closes it, in time order. A start is refused
  while a span is open (`IntervalError::AfterOpenSpan`) or before the end of
  the last span (`IntervalError::StartBeforeLastEnd`); an end is refused with
  `IntervalError::NoOpenSpan` when no span is open or `t` is not after the
  instant the span was (re-)opened, and `end_at(i64::MAX)` closes it too. A
  start at the end of the last span re-opens it, reading as one span with it,
  and an end at or before that start is refused, on the sequence as in one or
  several batches (`record_batch`), so the span recorded before is never cut.
  A start grows the observation time to its own instant and an end grows it to
  the closed span, so a start then an end give the interval sequence inserting the
  whole span gives, observation time included.
- Open spans, "ongoing": the last span of a `TimeIntervalSequence` may have
  started and not ended yet, its end unknown. Openness is held by the interval sequence
  (`is_open`, `open_start`), not by the span: a `TimeIntervalEvent` always has
  both bounds, and one ending at `i64::MAX` is an ordinary closed span. The
  open span is known only where it was observed: it covers the observation time from
  its start on, so its stored part and `active_duration` stop at the end of
  the observation time. A start adds its own instant to the observation time,
  so on a new interval sequence the open span is known there only and `complement` is
  unknown after it; moving the end of the observation time later with
  `with_observation_time` extends the open span to the new end, and over
  `ObservationTime::everything()` it reaches the end of time. An open
  interval sequence always has an observation time holding the instant it was opened
  on: narrowing the observation time (`observe`, `slice`,
  `with_observation_time`) keeps the span open, opened at `t_start` when that
  is later, and closes the interval sequence when it ends at or before that instant;
  the set operations follow the same rule.
- `insert` now returns a `Result`. While a span is open it refuses a span
  ending after the instant the span was opened, with the error a batch
  (`record_batch`) holding both the start and the span gives:
  `IntervalError::StartBeforeLastEnd` for a span starting at or before that
  instant, `IntervalError::AfterOpenSpan` after it. The result therefore does
  not depend on how batches are cut, but for a closed interval starting at the
  very instant opened in the same batch, which that batch records across the
  open instant. `extend` skips the spans `insert` refuses.
- Open spans in derived interval sequences: a result is open when it is ongoing because
  an input is. `union` is open when an operand is open and neither is known
  active to the end of time, `intersection` when both are open or one is open
  and the other known active to the end of time, and `difference` and
  `symmetric_difference` when the open operand meets one known inactive to the
  end of time. Closing a derived open span keeps what the operands' closed
  spans give after it, and a result whose closed part there is not one block
  from its open instant is closed; a derived open span may start later than
  its operands' and refuses an end before its own start. Openness is decided
  operation by operation, so results with the same spans and observation time may differ
  in it (`a ∪ (a ∪ b)` may be open where `a ∪ b` is closed). `complement`,
  `transform` and a closed span reaching `i64::MAX` are closed.
- `StreamSystem`, in module `stream_system` and at the crate root, replacing
  `SequenceSystem`: a `DatasetMode` and its streams by label.
  - `StreamSystem::batch()` and `live()` make an empty system in either mode
    (`new()` and `default()` are batch), `mode()` reads it and `set_mode(mode)`
    switches it. Live mode is a placeholder: it behaves exactly as batch mode.
  - Streams, each a sequence under its label, unique in the system:
    `insert_stream(sequence)` files it under its label and refuses one
    already held (`RecordError::Duplicate`); `relabel(old, new)` moves a
    stream to a new label, refusing an unknown `old` (`Unknown`) or a `new`
    another stream holds (`Duplicate`), its own label being a no-op;
    `remove_stream` returns the removed stream, `None` for an unknown label;
    `get`, `points`, `intervals`, `contains`, `len`, `is_empty`, and `labels`
    in label order.
  - `record_stream_event(label, event)` records one event as
    `Sequence::record_event` does, and `record_batch(events)`, a
    `BTreeMap<String, Vec<Event>>`, records each list as
    `Sequence::record_batch` does, all or nothing across streams: the first
    unknown label in label order (`RecordError::Unknown`), then the first
    refusing stream in label order (`RecordError::Refused`, holding the
    stream's `SequenceError` as its `error` and `source`), is the error, and
    nothing changes. Every changing method returns `RecordError`, which is
    `#[non_exhaustive]`.
  - An observation time of its own, when the system was recording:
    `observation_time()`, `None` for a new system, shared by every stream.
    Recording and `insert_stream` grow it to the hull of itself and every
    stream's and give it to every stream, so an open span is stored up to the
    shared end; a refused change leaves it as it was. Only a stream whose
    observation time differs from the system's is widened, so recording
    inside the observation time leaves the other streams untouched.
    `set_observation_time(observation_time)` widens it, refusing one that does
    not cover it with `RecordError::NotCovering { current, requested }`.
    `observe(&observation_time)` and `slice(range)` narrow it and every stream
    at once, to `None` when nothing is left. Narrowing the end forgets: a
    later record grows it back and every stream reads known inactive over
    the regrown stretch, and an open span started at or after the new end is
    closed, read known inactive until its end lands as a closed span.
    `ObservationTime` is `Hash`.
- `SequenceDescription` and `SystemDescription`, a sequence or a system
  without its data, at the crate root and in `sequences` and `stream_system`.
  A sequence description is a `label`, a `dtype` (`None` for an interval sequence), a
  `unit` and an `observation_time`; a system description is a `mode`, an
  `observation_time` and the descriptions of its streams.
  `Sequence::description()` and `StreamSystem::description()` (its streams in
  label order) read one off; `Sequence::from_description` builds the empty
  sequence described, and `StreamSystem::from_description` the system with
  every stream declared and empty, refusing a label given twice
  (`RecordError::Duplicate`) and a stream observed otherwise than the system
  (the new `RecordError::ObservationTimeDiffers`).
- The optional `serde` feature (off by default, its only dependency `serde`,
  so the default build has none): `Serialize` and `Deserialize` for the
  descriptions, observation times, values, events, units, dtypes, modes and
  expressions, with the `chronoloom::configuration` module documenting the
  format. Sequences and systems have no `serde` form: their configuration is
  saved as a description, with no format version.
  - A sequence description is its `label`, its `type`, its `unit` when it has
    one (`"seconds"` or `"milliseconds"`) and its `observation_time` when it
    has one, as one `[start, end]` pair; a key left out, or `null`, reads as
    `None`.
  - A system description is `{ "mode", "observation_time", "streams" }`, its
    mode `"batch"` or `"live"`, its observation time left out when `None`, and
    its streams, each a sequence description written without its
    observation time, which is the system's. A stream that gives one must give
    the system's, and a label that appears twice is refused, both naming the
    stream's label.
  - The `type` of a description is the `DType` of its points, as a `DType` is
    saved (`bool`, `integer`, `float` or `text`), or `intervals` for a
    interval sequence; any other tag is an error naming the tag, and a tag that is not
    text, a number included, an error naming the `type` field, in a system
    with the stream's label. A tag or a key given as UTF-8 bytes, as some
    formats write strings, reads as the same text.
- The optional `json-schema` feature (implies `serde`; adds `schemars` and
  `serde_json`, the latter with `float_roundtrip` on): `schemars::JsonSchema`
  for `DType`, `Unit`, `DatasetMode`, `ObservationTime`, the descriptions and
  the types of an expression (see `Expression` below), such as
  `schemars::schema_for!(Expression)`, the schema of a saved expression, and
  `configuration::sequence_description_json_schema()` and
  `configuration::system_description_json_schema()`, the schemas of the
  description documents.
- `Sequence::events()`, the events that record the sequence again: a point
  sequence's points as `Event::Point` in timestamp order (ties in stored
  order), an interval sequence's spans as `Event::Interval`, the open span cut at the
  instant it was (re-)opened, with what was recorded across that instant as a
  closed interval starting there. Recorded into an empty sequence of the same
  description, then widened to the original's observation time through a
  stream system (as `io::import_sequence` does), they give a sequence equal to
  it (a float NaN comes back bit for bit, but a sequence holding one is not
  equal even to itself).
- Module `io`, data in and out of sequences and systems, with no feature and
  no dependency: `Chunk`, events by stream label (what
  `StreamSystem::record_batch` takes); the traits `Source` (`next_chunk`,
  chunks until `None`) and `Sink` (`write_chunk`); `MemorySource`, over a
  `Vec<Chunk>` or any iterator of chunks, and `MemorySink`, which keeps the
  chunks (`chunks()`, `into_chunks()`), both never failing. `import_system`
  and `import_sequence` build what a description describes, record every
  chunk of a source into it, all or nothing per chunk, then widen it to the
  description's observation time, refusing with `ImportError` (`Source` for
  the source's error, `Record` for a `RecordError`: an undeclared label,
  refused events, data outside the observation time, a description that
  describes no system). `export_system` and `export_sequence` write one chunk
  per stream holding data, in label order, as its `Sequence::events()`, so an
  interval not closed and a closed interval at the same start, which read as
  an open span recorded across that start only in one chunk, are never
  separated. Exported, then imported with its own description, a system or a
  sequence is equal to itself, a float NaN aside (as above).
- The optional `parquet` feature (implies `serde`; adds `parquet`, two Arrow
  crates and `serde_json`): a stream in a Parquet file, or several in a folder
  with a file for each. `io::parquet::ParquetSink` (`create_file`,
  `create_folder`, `finish`) writes each stream with its description in the
  file's metadata, one row group per chunk, floats bit for bit, and never
  overwrites a file or writes to a folder that is not empty; in a folder, every
  stream gets a file named after its label, an empty one included.
  `io::parquet::ParquetSource` (`open_file`, `open_folder`, `descriptions()`)
  gives the same chunks back, those of a folder in label order. Both fail with
  `io::parquet::ParquetFileError`, which names the path and gives the
  underlying error, when there is one, as its `source()`. Other tools read the
  files too, and pyarrow shows the description in a table's metadata and keeps
  it when it writes the table back. Every file of a folder stays open until the
  sink is finished or the source dropped, so the operating system's limit on
  open files bounds the number of streams.
- With the `parquet` feature, `io::parquet::save_system` and
  `io::parquet::load_system` save a `StreamSystem` to a folder, a file per
  stream and its `SystemDescription` in `description.json`, and load it back
  equal; `io::parquet::save_sequence` and `io::parquet::load_sequence` do so
  for one `Sequence` in one file, and `io::parquet::save_sequences` and
  `io::parquet::load_sequences` for several in a folder, given back in label
  order. `load_system` refuses a folder whose `description.json` and files
  disagree on a stream (`ParquetFileError::DescriptionDiffers`). The folder of
  a system also loads with `load_sequences`.
- A runnable `overview` example (`cargo run --example overview`): a system
  of two point sequences and two interval sequences recorded in one batch, then
  `running ∩ ¬door_open` read as active, inactive and unknown.
- A runnable `home` example (`cargo run --example home`), the one the site's
  home page shows and draws: a temperature and two interval sequences recorded in one
  batch, then read back at one instant.
- A runnable `files` example (`cargo run --features parquet --example files`):
  a system saved to a folder of Parquet files and loaded back, as a system and
  as a set of sequences, and one stream saved to a file of its own.
- The API reference on docs.rs covers the optional features (`serde`,
  `json-schema` and `parquet`).
- The project site, <https://aelouassouli.github.io/chronoloom/>, the
  crate's homepage. It publishes the guide's core chapters (primitives,
  sequences, stream systems) after Concepts pages that introduce the basic
  concepts (primitives and events, with time, sequences and the stream
  system), an overview example page that shows the `overview` example as
  released (the README and the guide link it there, not to the repository's
  main branch), and links to the API reference of the latest release on docs.rs,
  to `chronoloompy` on PyPI and to the changelogs. The full guide is in
  `guide/`, one chapter per topic, set algebra, expressions and saving
  included, and its examples run as doctests. Its logo is a pixel stopwatch,
  with the full wordmark across the top of the home page.
- Two-valued operators, one function per operator. Over lists of events, in
  `primitives::interval::operators`: `and`, `or`, `not` (the complement over
  `[i64::MIN, i64::MAX)`), `shift(alpha)` and `transform(alpha, beta)`
  (`[s, e)` to `[s + alpha, e + beta)`, an interval whose bounds cross
  dropped). They take intervals in any order, overlapping or touching, read
  them as the maximal intervals they cover (so `transform` moves the ends of
  `[0, 10)` for `[0, 5)` and `[5, 10)`), drop the values and return normalized
  spans; a bound at `i64::MIN` or `i64::MAX` stays put and any other
  saturates, so none fails. In `primitives::time_point::operators`,
  `shift(alpha)` moves points, sorted by time with ties in input order, and
  `TimePointEvent::shifted(alpha)` moves one. Over sequences, built on them
  and each taking the label of its result: `and`, `or`, `not`, `shift` and
  `transform` on `TimeIntervalSequence` in `sequences::interval::operators`,
  and `shift` on `TimePointSequence` in `sequences::time_point::operators`.
  They read the spans (points) only, ignoring the observation time, and return
  a sequence observed over `ObservationTime::everything()`, empty or not,
  since nothing in it is unknown, with no unit: the three-valued methods agree
  with the operators on two such results, the `duration()` of its observation
  time saturates at `i64::MAX`, so a ratio over it needs a window of the
  caller's own, and `StreamSystem::insert_stream` given it as it is widens
  every stream to the whole range, so narrow it first with
  `with_observation_time`. An interval sequence with an open span is refused with
  `OperatorError::OpenInterval` (new, in `sequences`) naming its label. The
  three-valued methods `union`, `intersection`, `complement` and `transform`,
  and `TimeIntervalEvent::intersection`, `union` and `merged`, are unchanged.
- Module `expression`: `Expression`, a tree of operators over named leaves, a
  value independent of any data. Built with `Expression::leaf`, `equals`,
  `less`, `greater`, `and`, `or`, `!`, `shift`, `transform` and
  `Expression::apply`; `leaves()` lists its names, `causality()` how far
  ahead it reads (an upper bound: each operator counts a negative lookahead
  as zero), and `Display` writes it in a stable notation
  (`transform(a ∧ ¬b, 2, 5)`, `X > 5.0 ∧ X < 10.0`, the value operators
  before `¬` before `∧` before `∨`, names that are not identifiers quoted, a
  float constant always written as a float and a text constant quoted).
  `Operator` (`Equals { constant }`, `Less { constant }`,
  `Greater { constant }`, `Not`, `And`, `Or`, `Shift { alpha }`,
  `Transform { alpha, beta }`) declares its `signature` over `Shape`s
  (`Points(dtype)` or `Intervals`), its `Category` (`Value`, `Time`, `Set`,
  `Shape`, the four families of operators) and its `Causality` (`PastOnly`,
  `BoundedFuture(lookahead)`, `UnboundedFuture`); `expand`, the hook for
  derived operators, returns `None` for every operator today. The value
  operators keep the points whose value is equal to, below or above a
  constant `Value`, values and order kept, by the natural ordering of the
  dtype (a NaN passes none); a constant of another dtype than the points is
  not implemented by either layer. Operators compare and hash a float
  constant by its bits. `Expression`, `Operator`, `Shape`, `Category` and
  `Causality` are saved with `serde` (and described with `json-schema`, which
  `Value` now derives too), an expression read back writing the same
  notation; a float constant that is not finite writes as `null`.
  `Expression::shape(leaf_shape)` checks a tree and lists every `ShapeError`
  (`UnknownStream` for a leaf with no known shape, `Arity`, `WrongShape`,
  naming the node), an argument's error not repeated by its parent.
- Evaluating expressions, by two engines over the same tree, through one
  `Expression::evaluate(&bindings)`, generic over the `Layer` it is given.
  Over `EventBindings`, names bound to intervals (`intervals`, kept
  normalized) or to points of one dtype (`points` typed, or `point_values`,
  refusing a value of another dtype with `ValueTypeError`), it gives an
  `EventList` (`Intervals` or `Points { dtype, points }`). Over
  `SequenceBindings::new(sequences)`, a collection of `Sequence`s, each leaf
  the label of one, it gives a sequence labelled with the expression written
  out; `StreamSystem::evaluate(&expression)` does the same over the system's
  streams, leaving them unchanged.
- `Graph`, several named expressions evaluated at once, the way
  `Expression::evaluate` runs one. `Graph::compile(outputs, layer)` compiles
  them for a `Layer` into nodes in topological order (`Node::Leaf` or
  `Node::Apply` over earlier `NodeId`s), each leaf name one node read once,
  and lists every `ShapeError`: those of `Expression::shape`, `NotImplemented`
  (an operator the layer does not implement) and `DuplicateOutput`.
  `Graph::evaluate(layer)` evaluates each node once and returns the outputs by
  name, over sequences labelled with that name (`Layer::output`);
  `Graph::to_dot()` writes the graph in Graphviz DOT text.
- `EvaluationError`, why an expression or a graph has no value: `Shape`, the
  errors of compiling (so a stream the bindings do not know is
  `ShapeError::UnknownStream`, each name listed once, in order of first
  appearance, on either engine); `UnknownStream` and `LeafShape`, for a graph
  evaluated at another layer than it was compiled for; `NotImplemented`;
  `SeveralValues { operator, timestamp }`, a `∧` or `∨` over points finding
  two or more values at an instant; and over sequences `DuplicateLabel` (from
  `SequenceBindings::new`) and `Operator(OperatorError)` for an interval
  sequence with an open span, `OperatorError` also re-exported from
  `expression`.
- The set operators `∧` and `∨` over points: `Operator::And` and
  `Operator::Or` also take two or more `Points(dtype)` of one dtype and give
  the same. A set operator reads a sequence as an attribute present or absent
  at each instant, valued by the set of the values present; over points, `∧`
  gives a point where every argument has one and `∨` where any has one, with
  the one value present there (a float compared by its bits). Two or more
  values at an instant of the result are `EvaluationError::SeveralValues`,
  naming the operator and the first such instant, on both engines;
  `¬` over points stays `WrongShape`. Implemented over events by
  `primitives::time_point::operators::and` and `or` (failing with
  `SeveralValuesError`, comparing values with the sealed trait `SameValue`)
  and over sequences by `sequences::time_point::operators::and` and `or`.
- The comparisons built from the value and set operators, on `Expression`:
  `less_or_equal(c)` (`X < c ∨ X = c`), `greater_or_equal(c)`
  (`X > c ∨ X = c`), `not_equals(c)` (`X < c ∨ X > c`, keeping no NaN),
  `within(low, high)` (`(X > low ∨ X = low) ∧ X < high`) and `is_in(values)`
  (`X = a ∨ X = b ∨ …`, `None` for no value). Expanding to `∧` and `∨` over
  the same leaf, they refuse a point sequence holding two different values at
  one instant (`SeveralValues`), even when both satisfy the comparison, and
  all but `is_in` of one value keep one point for equal samples at one
  instant, where the value operators keep every sample.
- `Operator::StateActiveBetween`, the first shape operator, written
  `state_active_between(start, end)` and built by
  `Expression::state_active_between(start, end)`: two points of any dtypes,
  possibly different, to intervals, the state active from a start to the next
  end (a start opens a span when none is open, an end closes it; at an
  instant holding both, the start is read first when no span is open, giving
  `[t, t + 1)`, and the end first when one is, so back-to-back episodes
  merge: starts `{1, 4}` and ends `{4, 8}` give `[1, 8)`).
  Values are not read, a span never closed is dropped, and a start at
  `i64::MAX` opens nothing; its causality is `UnboundedFuture`. Implemented by
  `primitives::time_point::operators::state_active_between` and
  `sequences::time_point::operators::state_active_between`, which gives a
  closed interval sequence observed over everything, with no unit.
- `Sequence::with_observation_time(observation_time)`, which sets the
  observation time of the sequence inside as that sequence's own
  `with_observation_time` does: the result of an `evaluate`, observed
  everywhere, narrows to a window of the caller's without a match on its
  variant.
- `StreamSystem::derive(outputs)`, named expressions compiled into one graph
  over the system's streams and evaluated once, every result inserted as a
  stream under its name, narrowed to the system's observation time, which is
  unchanged (empty and observed over no instant in a system observed over
  none). A result is labelled observed over that whole observation time,
  even where its expression read instants outside it or a
  `state_active_between` span was left open: the operators are two-valued.
  Outputs read the streams only, not each other's results. All or
  nothing, refusing with `DeriveError` (`#[non_exhaustive]`, in
  `stream_system` and at the crate root): `Duplicate { label }` for an output
  name a stream already carries, `Evaluation(EvaluationError)` for any error
  of compiling (a name given twice among them) or evaluating.
- The `processing` example (`cargo run --features serde --example
  processing`): a stream system of motion and temperature readings, four
  streams derived from it (`state_active_between`, `within`, `∧`), each
  printed with its notation, its JSON form and its points or spans.

## Changed

- The crates.io page: the README's narrative moved to the guide, so the README
  is now a short introduction with links to the site, and the crate's
  description, which agrees with it, no longer claims online processing.
- The minimum supported Rust version is 1.88, which the `parquet` crate needs,
  and the crate is on the 2024 edition.

## Removed

- `RecordError::ShapeMismatch` and `ValueTypeMismatch`: the `SequenceError`
  inside `RecordError::Refused` carries them.
- `Attribute` and `SetOperation`, with `attribute()` and `set_attribute()` on
  the sequences and `Sequence::attribute()`: a sequence is described by its
  `label`.
- `TimeIntervalSequence::transformation()`: a transform is written into the
  label instead.
- `AnyPointSequence`: `Sequence` is one flat enum, with a variant per dtype
  (`Bool`, `Integer`, `Float`, `Text`, each holding a `TimePointSequence` of
  its value type) and `Interval` for an interval sequence, in place of `TimePoint` and
  `TimeInterval`. `Sequence::into_time_point::<T>()` replaces
  `AnyPointSequence::downcast`, and `Sequence::dtype()` replaces
  `AnyPointSequence::value_type_name()`.
- `SequenceSystem` and the `sequence_system` module: a `StreamSystem` holds,
  records into and reads the streams. Its `insert_stream` refuses a label
  already held, where `SequenceSystem::insert` replaced the sequence.
  `RecordError` stays at the crate root and is also in `stream_system`.
- `sequence_system::Batch`, the recording buffer, and `Batch` at the crate
  root: a system records a `BTreeMap` of events by label with
  `StreamSystem::record_batch`.
- The `attribute` field of every `RecordError` variant, replaced by `stream`.
- `PointValue` for any value type but `bool`, `i64`, `f64` and `String`: the
  trait is sealed, so a point sequence in a `StreamSystem` carries one of
  those four basic types, and `&str` values become `String`. A
  `TimePointSequence` on its own still takes any value type.
- Reading points back as a type that is not a `PointValue`:
  `StreamSystem::points`, `Sequence::as_time_point` and
  `Sequence::into_time_point` are bounded by `PointValue`, so a wrong type is a
  compile error rather than `None`.

# 0.3.1 - 2026-10-22

## Added

- `TimePointEvent` and `TimeIntervalEvent` are `#[repr(C)]`, and their layout
  is now part of the public API: timestamp then value, and start, end, then
  value. A sequence's memory can therefore be read in place from outside Rust,
  which is what lets the Python bindings hand out NumPy views of a sequence
  rather than copies.

## Fixed

- The README no longer describes `chronoloompy` as a pydantic model layer; it
  is now an API over this crate.

## Removed

- The `[dependencies]` snippet from the README. It pinned a version by hand and
  went stale with each release; `cargo add chronoloom` picks the current one.

# 0.3.0 - 2026-10-22

## Added

- `primitives`, the event vocabulary the rest of the library builds on. Both
  shapes are generic over the value they carry, so a payload can be a
  measurement, a label, a set of tags, or nothing at all (`()`).
- `primitives::TimePointEvent`, a value anchored to a single instant with no
  duration.
- `primitives::TimeIntervalEvent`, a value attached to a half-open span
  `[start, end)`. Construction is validated: `end` must be strictly after
  `start`, so empty and inverted spans are rejected and every interval covers
  at least one instant. `TimeIntervalEvent::span` builds the valueless case.
- `primitives::IntervalError`, the validation failure returned by those
  constructors, implementing `Display` and `std::error::Error`.
- `primitives::Timestamp`, an alias for `i64` naming the crate's time unit.
- The three types and the error are re-exported at the crate root.
- `TimeIntervalEvent::intersection`, the span where both intervals are active,
  or `None` where they never are. Intervals that merely touch share no instant
  and so do not intersect.
- `TimeIntervalEvent::union`, the spans covered by either interval: one when
  they combine, two — ordered by start — when a gap keeps them apart.
  Intervals that touch combine, since `[0, 5)` and `[5, 9)` together cover
  exactly `[0, 9)`. Both operations work on the time dimension only: they
  accept intervals carrying different kinds of value, consume neither, and
  return valueless spans.
- `sequences`, holding ordered collections of events.
- `sequences::TimePointSequence`, a collection of point events that is always
  in time order however the events arrive. Events sit contiguously, sorted by
  timestamp, so lookups binary-search that maintained order rather than
  scanning, and adding an event that belongs at the end — the usual case for
  events arriving in time order — costs no shifting at all. Several events may
  share an instant, where they keep the order they were added; `len` counts
  events and `instant_count` counts instants.
- Every `TimePointSequence` has an attribute, the quantity it records, so
  `new` and `from_events` take it first, and `attribute`, `set_attribute`,
  `label` and `Display` read and change it. The attribute is part of equality:
  two sequences holding the same events for different attributes are not
  equal. There is no sequence without one, so neither `Default` nor `FromIterator` is
  implemented — the same reason `TimeIntervalSequence` has neither.
- Window and neighbour queries on that sequence: `range` over any Rust range,
  `first` / `last`, `before` / `after` (both bounds inclusive), and `nearest`,
  which returns the closest event in either direction and breaks a tie toward
  the earlier one.
- Slice and positional access: `as_slice`, `get` (by instant) and `range` both
  return slices of the sequence itself rather than copies, and `nth` plus an
  `Index<usize>` impl read by position in constant time.
- `TimePointSequence::from_events` and `into_events`, for building a sequence
  from data that already exists and getting it back out. `from_events` sorts
  the `Vec` it is given in place rather than building a second one, and leaves
  already-ordered input alone; `into_events` hands back the `Vec` unchanged.
- `Extend` and `IntoIterator` for `TimePointSequence`, owned and borrowed.
  `Extend` reorders only when the additions actually broke the order.
- `sequences::TimeIntervalSequence`, the other sequence shape: one state over
  time, as the spans during which it was active. Every span means the same
  thing, so the sequence carries no per-span value — when state values are
  modelled they will belong to the sequence as a whole.
- That timeline is kept **normalized**: sorted by start, pairwise disjoint, and
  with no two spans left touching. Overlapping *and touching* spans merge as
  they arrive, since `[0, 5)` and `[5, 9)` together cover exactly `[0, 9)` —
  the same rule `TimeIntervalEvent::union` applies to a pair. Consequently
  `len` counts the spans remaining after merging rather than the number
  inserted, and two sequences are equal exactly when they cover the same
  instants, however they were built.
- `TimeIntervalSequence::from_spans` / `into_spans`, `insert` (merging),
  `remove` by position, `at` and `contains` for whether the state was active at
  an instant, plus `as_slice`, `nth`, `first` / `last`, `iter`, and the
  `FromIterator` / `Extend` / `IntoIterator` / `Index` impls, mirroring
  `TimePointSequence` wherever the two shapes agree.
- Both sequences are re-exported at the crate root.
- Set algebra between two `TimeIntervalSequence`s: `union` (either timeline),
  `intersection` (both), `difference` (this one but not the other), and
  `symmetric_difference` (exactly one — the XOR). Every operation borrows both
  operands, leaves them untouched, and returns a new sequence.
- Because both timelines are already normalized, each operation is a single
  pass over the two with no sorting — linear in their combined length. Results
  come back normalized by construction, so nothing is re-sorted either.
- `TimeIntervalSequence::active_duration`, the total time the timeline covers.
  Maintained as spans arrive and leave rather than computed on demand, so
  reading it is constant time. It counts covered *instants*, not inserted
  spans: overlapping inserts contribute their union once, and touching spans
  contribute the whole they merge into — normalization is what makes the total
  well defined. Unsigned and never saturating, unlike
  `TimeIntervalEvent::duration`, which must clamp to stay in `i64`: spans are
  disjoint and bounded by `i64`, so a total cannot exceed
  `i64::MAX - i64::MIN`, which `u64` represents exactly. Equality is unchanged
  and still compares coverage alone.
- `TimeIntervalEvent::merged`, the single span covering two intervals, or
  `None` when a gap separates them. The non-allocating counterpart to `union`,
  which now delegates to it — so whether two intervals combine, and into what,
  has one definition. Completes the trio with `intersection`: what two
  intervals share, what they cover together, and the unconditional answer.
- `TimeIntervalSequence::transform`, the temporal transformation `A[alpha,
  beta]`: `alpha` shifts every span's lower bound and `beta` its upper, turning
  `[s, e)` into `[s + alpha, e + beta)`. Because the two bounds move
  independently, widening a timeline can merge spans the shift brings together
  — including a gap closed to exactly zero — and narrowing it drops spans no
  wider than the shrinkage, so the result is re-normalized rather than merely
  re-bounded. Only the difference `alpha - beta` decides which of the two
  happens, so a call can drop spans or merge them, never both. Shifting every
  bound by the same amount preserves their order, which keeps it to a single
  pass with no sorting.
- `IntervalError::BoundOverflow`, reported when a `transform` shift pushes a
  bound outside the timestamp range. It is the one piece of arithmetic in the
  crate driven by caller-supplied numbers rather than by bounds that already
  exist, so it returns an error instead of panicking, and it transforms nothing
  when it does. The enum is `#[non_exhaustive]`, so the new variant does not
  break exhaustive matches.
- `sequence_system`, holding `SequenceSystem`: the sequences describing one
  subject, side by side, the way a sensor system holds its sensors — one
  sequence per attribute. Point sequences of any value type sit next to
  timelines, so `f64` readings, `String` log lines and an uptime state can
  belong to one system. Each sequence is filed under its own attribute, so the
  attribute it is found by is always the one it carries — a derived timeline
  is filed under its derivation, `up ∪ busy` for instance, and a transformed
  one under `up[1, 2]`. Sequences are kept sorted by attribute, and two systems
  are equal when they hold equal sequences for the same attributes.
- `SequenceSystem::insert` (returning whatever sequence the attribute held
  before), `remove`, `clear`, `get`, `contains`, `len`, `is_empty`,
  `attributes`, `iter`, and typed reads `points::<T>` and `intervals`.
  `FromIterator`, `Extend` and `IntoIterator` (owned and borrowed) are
  implemented; of two sequences for one attribute, the later is kept.
- Recording, for events arriving as a stream: `record_point` and `record_span`
  add one event to an existing sequence in place, and `record_batch` records
  a `Batch` — events for many attributes, with one value type per push — all
  or nothing. Every push in a batch is checked before anything is recorded,
  and each then goes in through its sequence's `Extend`, so a batch of
  in-order events costs no sorting. Recording never creates a sequence, so a
  misspelt attribute is an error rather than a new sequence, and the system
  never lends a sequence out mutably, so no sequence can change attribute
  while filed under its old one.
- `RecordError`, the failure recording returns: an unknown attribute, the
  other shape of sequence, or another value type, naming both types. It
  implements `Display` and `std::error::Error`, and is `#[non_exhaustive]`.
- `Sequence`, a member of either shape, with `attribute` (for a timeline, its
  transformation included), `label`, `len`, `is_empty`, `as_time_point::<T>`
  and `as_time_interval`.
- `AnyPointSequence`, a point sequence whose value type is known only at run
  time, recovered with `downcast_ref` or `downcast`, and `PointValue`, the
  bounds a value type needs to join a system — `Clone`, `Debug`, `PartialEq`,
  `Send`, `Sync` and `'static`, implemented automatically for every type that
  meets them. Systems are therefore `Send` and `Sync`.
- `SequenceSystem`, `Sequence`, `AnyPointSequence`, `Batch`, `RecordError` and
  `PointValue` are re-exported at the crate root.

## Removed

- The `algebra` module, and with it `algebra::intersection`. Intersection now
  lives on the primitive as `TimeIntervalEvent::intersection`, so the half-open
  rule has a single definition instead of one for tuples and one for events.
  Callers holding `(start, end)` pairs build a `TimeIntervalEvent` first.

# 0.2.0 - 2026-08-20

## Fixed

- Releasing now runs the full CI suite before publishing. `cd-chronoloom` calls
  `ci-chronoloom` as a reusable workflow and gates the crates.io publish on it;
  previously a tag published whatever it pointed at without running a single
  test. This replaces the standalone `cargo publish --dry-run` step, which the
  reused `package` job already performs.
- `ci-chronoloom` no longer runs on pushes to `main`. A pull request check
  already tests the merge result, so the post-merge run duplicated it.

## Added

- Initial standalone crate, extracted from the combined `timewarp` crate that
  previously served as both the Rust logic and its PyO3 binding.
- `algebra::intersection` for half-open intervals, with doc tests.
- `make release-fix` / `release-minor` / `release-major` (and
  `make chronoloom-release-*` from the repo root) bump the version, date the
  changelog, refresh `Cargo.lock`, then commit and tag. Nothing is pushed.
- Release automation: a `chronoloom-v*` tag publishes to crates.io via Trusted
  Publishing (OIDC, no stored token) after a manual approval, and cuts a GitHub
  Release from this changelog. The tag is rejected unless its commit is on
  `main`, its version matches `Cargo.toml`, and this file documents it.
