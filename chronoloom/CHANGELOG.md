# Unreleased

## Added

- `Extent`, the instants a sequence was observed over, as normalized spans.
  Every `TimeIntervalSequence` and `TimePointSequence` carries one, defaulting
  to everything, so existing behaviour is unchanged. `observed()`,
  `is_observed(t)`, `with_observed(extent)` and `observe(&extent)` read, set and
  narrow it, clipping the data to it. Inserting an event outside the extent
  grows it. Equality includes the extent; `covers_same` does not.
- The set operations and `transform` of `TimeIntervalSequence` follow
  three-valued logic: a result is known wherever it can be decided from what is
  known, and its extent says where. `TimeIntervalSequence::complement` is the
  observed instants that are not active, labelled `¬A` (`Attribute::Complement`).
- `slice(range)` on `TimePointSequence`, `TimeIntervalSequence`, `Sequence` and
  `StreamSystem`: the data and extent inside the range, with labels and the
  processor a derived stream came from kept. A reversed range gives an empty,
  unobserved result.
- Timelines fed as things happen: `TimeIntervalSequence::start_at(t)` opens a
  new last span and `end_at(t)` closes it, in time order. A start is refused
  while a span is open (`IntervalError::AfterOpenSpan`) or before the end of
  the last span (`IntervalError::StartBeforeLastEnd`); an end is refused with
  `IntervalError::NoOpenSpan` when no span is open or `t` is not after the
  instant the span was (re-)opened, and `end_at(i64::MAX)` closes it too. A
  start at the end of the last span re-opens it, reading as one span with it,
  and an end at or before that start is refused, on the sequence as in one or
  several updates, so the span recorded before is never cut. A start grows the
  observed extent by its own instant only and an end grows it to the closed
  span, so a start then an end cover what inserting the whole span covers, and
  over one run of the extent give the same timeline, extent included.
- Open spans, "ongoing": the last span of a `TimeIntervalSequence` may have
  started and not ended yet, its end unknown. Openness is held by the timeline
  (`is_open`, `open_start`), not by the span: a `TimeIntervalEvent` always has
  both bounds, and one ending at `i64::MAX` is an ordinary closed span. The
  open span covers the run of the extent holding its start, from the start on,
  and is unknown after it, so its stored part stops there, `active_duration`
  counts it up to there, and narrowing the extent (`observe`, `slice`) keeps it
  open. `insert` now returns a `Result` and refuses a span ending after the
  instant the open span was opened.
- Open spans in derived timelines: a result is open when it is ongoing because
  an input is. `union` is open when an operand is open and neither is known
  active to the end of time, `intersection` when both are open or one is open
  and the other known active to the end of time, and `difference` and
  `symmetric_difference` when the open operand meets one known inactive to the
  end of time. Closing a derived open span keeps what the operands' closed
  spans give after it, and a result whose closed part there is not one block
  from its open instant is closed; a derived open span may start later than
  its operands' and refuses an end before its own start. Openness is decided
  operation by operation, so results with the same spans and extent may differ
  in it (`a ∪ (a ∪ b)` may be open where `a ∪ b` is closed). `complement`,
  `transform` and a closed span reaching `i64::MAX` are closed. The formulas
  follow: `State` keeps the stream's open span, `And` and `Or` are the set
  operations, `Not`, `Shift`, `While` and `Occurs` are closed, and `Between`
  gives an open span for a start that no end follows. A derived timeline is
  not meant to be ended by hand: a `StreamSystem` sends ends to the recorded
  streams only.
- The `processing` module, re-exported at the crate root. A `Formula` is data
  that describes a state (`State`, `Between`, `While`, `Occurs`, `Not`, `And`,
  `Or`, `Shift`), read from the streams of a `StreamSystem` through `Pattern`s,
  a stream id and a `Condition` on the values of that stream, and evaluated
  three-valued with an extent. A `Shift` never fails, keeping bounds at the
  ends of time and saturating the others. A `Between` span that no end event
  closes is open (see open spans in derived timelines).
  `Formula::hold(pattern, ticks)` is `Occurs` held for `ticks` ticks, as a
  `Shift` rather than a variant, and panics unless `ticks` is at least one.
  `Formula::conjunctive_normal_form` rewrites a formula as an `And` of `Or`s of
  literals denoting the same spans and extent, its openness aside. `Events`
  (`Matching`, `Changes`) are the formulas whose result is points.
- Step values, with no new sequence shape: a step is a point sequence of its
  changes read with sample and hold. `Formula::while_within(pattern, timeout)`
  is a `While` whose sample stops holding `timeout` ticks after it was taken,
  unknown from then until the next sample (it panics unless `timeout` is
  positive). `Events::changes(id)` is the points of a stream of any value type
  with each repeat dropped, keeping the first sample of each run of the extent.
- `Processor`, in module `processor` and at the crate root: one recipe with an
  id of its own (`ProcessorId`, a string newtype like `StreamId`), a `Recipe`
  (a `Timeline` formula or `Points` events) and the stream id of the one output
  it produces. `Processor::new(id, output, recipe)` builds one; `id`, `output`,
  `recipe` and `inputs` read it. A formula may read another processor's
  output, and one reading its own output is `ProcessError::Cycle { streams }`.
  `Processor::evaluate` gives the output over a `StreamSystem` once, storing
  nothing.
- Declared inputs and validation: `Processor::with_input(id, Input)` says what a
  processor expects of a stream it reads (a timeline, or points of a value
  type); without declarations a processor reads each stream as its formula
  reads it. `Processor::validate` lists every problem without a system, in a
  stable order, with `ProcessError::{InOutput, InputIsOutput}`, `check` reports
  the first, and a `StreamSystem` holds the streams to the declarations.
- `StreamId`, the identity of a stream, kept apart from its attribute (its
  description): two streams may share an attribute under different ids, and
  `StreamSystem::relabel` replaces a stream's attribute, keeping its id and
  data.
- `AnyValue`, a point value whose type is known only at run time, read back
  with `downcast_ref` or `downcast` as one of the `PointValue` types.
- `StreamSystem`, in module `stream_system` and at the crate root, replacing
  `SequenceSystem`: a `DatasetMode`, its streams by `StreamId` and its
  processors by `ProcessorId`.
  - `StreamSystem::batch()` and `live()` make an empty system in either mode
    (`new()` and `default()` are batch), `mode()` reads it and `set_mode(mode)`
    switches it. Live mode is a placeholder: it behaves exactly as batch mode.
  - Streams: `insert_stream`, `remove_stream`, `relabel` (a stream's attribute,
    kept apart from its id), `get`, `points`, `intervals`, `contains`, `len`,
    `is_empty`, `stream_ids` (every id), `streams` and `derived`.
  - Processors: `add_processor` evaluates a processor and keeps its output, a
    derived stream, up to date; it refuses an id it holds
    (`UpdateError::ProcessorTaken`), an output already in use
    (`UpdateError::Taken`) or a read of a stream it does not hold.
    `processor(id)`, `producer(stream)`, `is_derived(stream)` and
    `remove_processor(id)` (`UpdateError::UnknownProcessor`) find and remove
    them. The system evaluates its processors in an order computed from what
    they read, each after the processors whose outputs it reads and otherwise
    by id, and `processors()` lists them in it. What a processor reads cannot
    be removed (`UpdateError::Read`).
  - A derived stream, timeline or points, is labelled with its processor's
    formula written out, and labels are unique among derived streams:
    `add_processor` refuses a processor whose formula another one already has
    (`UpdateError::LabelTaken`).
  - Derived streams are read-only (`UpdateError::Derived`) and follow every
    change. `update(Update)` records points, spans, starts and ends
    (`Update::points`, `spans`, `starts` and `ends`, by stream id) all or
    nothing, a timeline's in time order with an end before a start at one
    instant (`RecordError::Timeline` when a timeline refuses one), and
    evaluates again only the processors whose inputs were updated
    or are the output of a processor that changed. It returns a `Report`:
    `changed()`, the derived streams whose content changed, and `evaluated()`,
    the outputs of the processors that ran. `observe(&extent)` narrows every
    stream at once.
  - A recorded stream stays as it was recorded: cleaning one is a processor
    writing a new derived stream.
- The optional `serde` feature (the only dependency, off by default, which
  leaves the default build with none): `Serialize` and `Deserialize` for
  sequences, extents, formulas, processors and systems, with the
  `chronoloom::serialisation` module documenting the format. A
  `TimePointSequence`, a `TimeIntervalSequence`, a `StreamSystem` and a
  `Processor` are documents that start with `"format": 2` (`FORMAT_VERSION`),
  and a reader refuses any other number.
  - A system is `{ "format": 2, "mode", "streams", "processors" }`, its mode
    `"batch"` or `"live"`, with the recorded streams and the processors in
    evaluation order. Derived streams are not stored but evaluated again on
    load over the saved streams, so a `slice`, whose derived streams are not
    what the processors give over its own streams, loads with different ones. A
    processor that fails over the streams is the error of the load. A
    stream is its id, under `stream`, and its tagged `sequence`; a pattern
    and a declared input name the stream they read under `stream` too.
  - A processor is its `id`, `output`, `formula` (with the variants `state` and
    `events`) and, when it declares any, `inputs`.
  - Loading validates: spans and extents are normalized, a span that ends
    before it starts is refused, events are sorted, data outside the extent is
    refused (a point at `i64::MAX` excepted), and a processor must pass
    `Processor::check`. Point streams of a system and the patterns of a
    processor are tagged with one of `f64`, `i64`, `bool` and `text`; any other
    tag is an error naming the stream id. The open span of a timeline is written
    from its start with the end `null`; a closed span to `i64::MAX` writes its
    end as a number.
- The optional `json-schema` feature (implies `serde`; adds `schemars` and
  `serde_json`): `serialisation::processor_json_schema()` returns the JSON
  Schema of the processor document.

## Fixed

- A span reaching the instant a span was opened is refused however the updates
  are cut: with a span open since 10, `insert` of `[5, 15)` is refused with
  `IntervalError::StartBeforeLastEnd`, as an update holding both the start and
  the span refuses it, rather than accepted and merged into the open span. A
  span starting at that instant is refused the same way, and one starting
  after it with `IntervalError::AfterOpenSpan`. `extend` skips the spans
  `insert` refuses, rather than absorbing those starting after the open
  instant, so ending the open span no longer reads them as inactive.
- An open span no longer claims what was not observed. On the default extent,
  everything, `start_at(t)` cuts the extent at `t`, so the open span is known
  at `t` only: `active_duration` is finite, and `complement` and `Not` are
  unknown after `t` rather than inactive. Over an extent with gaps, the open
  span covers the run holding its start, and the runs after it are left out of
  the extent, unknown, since the span may have ended in a gap; `with_observed`
  reads an open timeline the same way. `Between` reads its points alike: a span
  left open in an earlier run is open, with the runs after it unknown, rather
  than closed with them inactive; an end in a later run closes the span from
  its start, across the gap; and over the default extent a span left open is
  known at its start only. `State` over a timeline fed by starts and ends on
  the default extent, then given a bounded extent with `with_observed`, is
  `Between` over the points that fed it over that extent. Fed over an extent
  with gaps set first, or narrowed afterwards as a `StreamSystem` does, the
  two differ after an end in a later run: the timeline reads the gap before
  the end as active and the runs after the end as unknown, where `Between`
  reads them unknown and inactive. `observe`,
  `slice` and loading an open timeline cut the runs after the open span's own
  in the same way, and `with_observed(Extent::everything())` on an open
  timeline is cut at its open instant, as a start is: an open span cannot be
  observed to the end of time, since an explicit `[i64::MIN, i64::MAX)` is the
  default extent.

## Removed

- `SequenceSystem`, the `sequence_system` module and their `serde` support:
  a `StreamSystem` holds, records into and reads the streams. `Sequence`,
  `AnyPointSequence`, `PointValue` and `RecordError` stay at the crate root and
  are also in `stream_system`, as are the new `StreamId` and `AnyValue`.
- `sequence_system::Batch`, the recording buffer: it is now
  `stream_system::Update` (also at the crate root), and `Batch` is no longer at
  the crate root. `Update::points` and `Update::spans` take a stream id.
- The `attribute` field of every `RecordError` variant, replaced by `stream`.
- `PointValue` for any value type but `bool`, `i64`, `f64` and `String`: the
  trait is sealed, so a point sequence in a `StreamSystem` (and an `Update`, a
  `Pattern` or an `AnyValue`) carries one of those four basic types, and `&str`
  values become `String`. A `TimePointSequence` on its own still takes any value
  type.
- Reading points back as a type that is not a `PointValue`:
  `StreamSystem::points`, `Sequence::as_time_point` and the `downcast_ref` and
  `downcast` of `AnyPointSequence` and `AnyValue` are bounded by `PointValue`,
  so a wrong type is a compile error rather than `None`.
- Support for Rust older than 1.85: the crate is now on the 2024 edition, and
  its minimum supported Rust version is 1.85.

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
