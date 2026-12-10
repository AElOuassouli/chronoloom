# Saving and loading

Behind the `serde` feature, which is off by default and adds the `serde`
dependency (`cargo add chronoloom --features serde`), the configuration of a
sequence or a system is saved and loaded with any self-describing format. The
configuration is a description without the data: a `SequenceDescription` is a
sequence's label, the `DType` of its points (or that it is a timeline), its
unit and its observation time; a `SystemDescription` is a system's mode, its
observation time and the descriptions of its streams. `description()` reads
one off a `Sequence` or a `StreamSystem`, and `from_description` builds an
empty sequence, or a system with every stream declared and empty, ready to
record into. The data, the events and spans, is not saved with it:
sequences and systems have no `serde` form of their own, and their data
goes through `io`, the next part of the library to come. An `Expression` is
saved as its tree, and reads back to the same expression (see
[Expressions](expressions.md)).

The examples use JSON, and need the feature, so the guide does not compile
them: the same examples run as doctests of the `configuration` module.

```rust,ignore
use chronoloom::{StreamSystem, SystemDescription, TimePointEvent, TimePointSequence};

let mut system = StreamSystem::batch();
system.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(3, 4_i64),
    TimePointEvent::new(9, 8_i64),
]))?;

let saved = serde_json::to_string(&system.description())?;
assert_eq!(
    saved,
    r#"{"mode":"batch","observation_time":[3,10],"streams":[{"type":"integer","label":"count"}]}"#
);
let loaded: SystemDescription = serde_json::from_str(&saved)?;
let empty = StreamSystem::from_description(&loaded)?;
assert_eq!(empty.description(), system.description());
assert!(empty.get("count").is_some_and(|stream| stream.is_empty()));
# Ok::<(), Box<dyn std::error::Error>>(())
```

A description is written with its `label`, its `type`, its `unit` when it has
one (`"unit": "milliseconds"`) and its `observation_time` when it has one, as
the pair `[start, end]`. A system's description is written as its mode
(`"mode": "batch"` or `"live"`), its observation time and its streams, each
without its observation time, which is the system's.

## Loading validates

A description that loads can be built: an observation time that ends before
it starts is refused, and so are an unknown unit or mode. In a system, a
label that appears twice is refused, and so is a stream that gives an
observation time other than the system's; a stream that gives none reads with
the system's. A refusal says what was wrong and names the stream's label.
`StreamSystem::from_description` refuses the same two cases in a description
built in code, with `RecordError::Duplicate` and
`RecordError::ObservationTimeDiffers`.

## Types

A description is tagged with its `type`: the `DType` of the values of its
points, as a `DType` is saved, `"bool"`, `"integer"` (for `i64`), `"float"`
(for `f64`) or `"text"` (for `String`), or `"intervals"` for a timeline. The
set is closed, so loading a description with another tag is an error naming
the tag (and, in a system, the stream's label). A tag is read as text only: a
number (which `serde` would otherwise read as the index of a tag), or any
other value that is not text, is an error naming the `type` field. A tag or a
key given as bytes that are valid UTF-8, as some formats write strings, reads
as the same text.

## A JSON Schema

Behind the `json-schema` feature, `sequence_description_json_schema()` and
`system_description_json_schema()`, in the `configuration` module, give the
JSON Schema of each description document.

## Values and events

A `Value` and an `Event` are saved as `serde` derives them. Their float is
written as `serde` writes an `f64`, which `serde_json` writes as `null` when
it is not finite: a `Value::Float` of a NaN saved with `serde_json` reads
`{"float": null}`, and does not load back.

The shapes are in the `configuration` module documentation.
